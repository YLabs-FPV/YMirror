use anyhow::{Context, Result, ensure};

use super::bits::{BitReader, BitWriter, escape, unescape};
use super::params::{Pps, Sps};
use super::{IDR, kind};

/// A sane header has a handful of these; more means it was misread
const MAX_OPERATIONS: usize = 128;

/// What a slice header gets rewritten from and to
pub struct Rewrite<'a> {
    pub sps: &'a Sps,
    pub pps: &'a Pps,
    pub dji_sps: &'a Sps,
    pub dji_pps: &'a Pps,
}

/// The header fields that survive into the rewritten slice
struct Header {
    first_mb: u32,
    slice_type: u32,
    pps_id: u32,
    frame_num: u32,
    idr_pic_id: Option<u32>,
    /// Present on P slices: the override flag, then its count
    ref_override: Option<Option<u32>>,
    /// Reference list changes, as the run of codes that spells them
    reordering: Option<Vec<u32>>,
    /// Both IDR flags, or the one that says operations follow
    marking: Vec<u32>,
    marking_operations: Vec<u32>,
    cabac_init: Option<u32>,
    qp_delta: i32,
}

impl Rewrite<'_> {
    /// The slice as the goggles' parameter sets describe it. Only the
    /// header changes: the picture data behind it is copied as it is, which
    /// is why the encoder has to match in everything else
    pub fn slice(&self, nal: &[u8], ref_idc: u8, idr_pic_id: Option<u32>) -> Result<Vec<u8>> {
        let payload = unescape(nal.get(1..).context("empty slice")?);
        let is_idr = kind(nal) == IDR;
        let mut r = BitReader::new(&payload);
        let mut header = self.read(&mut r, is_idr, ref_idc != 0)?;
        if is_idr {
            header.idr_pic_id = idr_pic_id.or(header.idr_pic_id);
        }
        // CABAC data starts on the next byte boundary
        let data = payload
            .get(r.position().div_ceil(8)..)
            .context("slice has no picture data")?;

        let mut out = vec![(ref_idc << 5) | kind(nal)];
        out.extend_from_slice(&self.write(&header));
        out.extend_from_slice(data);
        Ok(escape(&out))
    }

    fn read(&self, r: &mut BitReader, is_idr: bool, is_reference: bool) -> Result<Header> {
        let first_mb = r.ue()?;
        // Types 5 to 9 mean the same as 0 to 4, plus a promise about the
        // rest of the picture that the goggles' encoder never makes
        let slice_type = r.ue()? % 5;
        ensure!(slice_type != 1, "a B-frame: set bframes=0");
        let pps_id = r.ue()?;
        let frame_num = r.bits(self.sps.frame_num_bits)?;
        let idr_pic_id = if is_idr { Some(r.ue()?) } else { None };
        // The goggles work the picture order out from frame_num
        if self.sps.poc_type == 0 {
            r.bits(self.sps.poc_lsb_bits)?;
        }

        let is_p = slice_type == 0 || slice_type == 3;
        let (mut ref_override, mut reordering) = (None, None);
        if is_p {
            let count = if r.bit()? == 1 { Some(r.ue()?) } else { None };
            ref_override = Some(count);
            reordering = Some(read_reordering(r)?);
            let refs = count.map_or(self.pps.default_refs, |minus1| minus1 + 1);
            ensure!(
                refs <= self.dji_sps.ref_frames,
                "predicted from {refs} reference frames: set ref=1"
            );
            if self.pps.weighted_pred {
                let refs = count.map_or(self.pps.default_refs, |minus1| minus1 + 1);
                skip_weights(r, refs)?;
            }
        }

        let (mut marking, mut marking_operations) = (Vec::new(), Vec::new());
        if is_reference && is_idr {
            marking = vec![r.bit()?, r.bit()?];
        } else if is_reference {
            marking = vec![r.bit()?];
            if marking[0] == 1 {
                marking_operations = read_marking(r)?;
            }
        }

        // An encoder that keeps more frames than the goggles could reach
        // for one they have already dropped
        let reaches_back = reordering.as_ref().is_some_and(|codes| !codes.is_empty())
            || !marking_operations.is_empty();
        ensure!(
            self.sps.ref_frames <= self.dji_sps.ref_frames || !reaches_back,
            "manages more reference frames than the goggles keep: set ref=1"
        );

        let has_cabac_init = self.pps.cabac && slice_type != 2 && slice_type != 4;
        let cabac_init = if has_cabac_init { Some(r.ue()?) } else { None };
        let qp_delta = r.se()?;
        // The goggles' PPS has no deblocking fields, so these go. The
        // encoder must leave the filter at its defaults (deblock=0:0)
        if self.pps.deblocking_control && r.ue()? != 1 {
            r.se()?;
            r.se()?;
        }
        Ok(Header {
            first_mb,
            slice_type,
            pps_id,
            frame_num,
            idr_pic_id,
            ref_override,
            reordering,
            marking,
            marking_operations,
            cabac_init,
            qp_delta,
        })
    }

    fn write(&self, h: &Header) -> Vec<u8> {
        let mut w = BitWriter::default();
        w.ue(h.first_mb);
        w.ue(h.slice_type);
        w.ue(h.pps_id);
        let bits = self.dji_sps.frame_num_bits;
        w.bits(h.frame_num % (1 << bits), bits);
        if let Some(id) = h.idr_pic_id {
            w.ue(id);
        }
        if let Some(count) = h.ref_override {
            w.bit(count.is_some() as u32);
            if let Some(count) = count {
                w.ue(count);
            }
        }
        if let Some(codes) = &h.reordering {
            w.bit(!codes.is_empty() as u32);
            codes.iter().for_each(|&code| w.ue(code));
        }
        h.marking.iter().for_each(|&bit| w.bit(bit));
        h.marking_operations.iter().for_each(|&code| w.ue(code));
        if let Some(idc) = h.cabac_init {
            w.ue(idc);
        }
        // The delta is relative to the PPS's starting QP, which differs
        w.se(h.qp_delta + self.pps.init_qp - self.dji_pps.init_qp);
        w.align();
        w.into_bytes()
    }
}

/// ref_pic_list_modification: empty when the flag is off
fn read_reordering(r: &mut BitReader) -> Result<Vec<u32>> {
    let mut codes = Vec::new();
    if r.bit()? == 0 {
        return Ok(codes);
    }
    loop {
        let operation = r.ue()?;
        codes.push(operation);
        if operation == 3 {
            return Ok(codes);
        }
        if operation <= 2 {
            codes.push(r.ue()?);
        }
        ensure!(codes.len() < MAX_OPERATIONS, "bad reference list changes");
    }
}

/// The memory management operations of dec_ref_pic_marking
fn read_marking(r: &mut BitReader) -> Result<Vec<u32>> {
    let mut codes = Vec::new();
    loop {
        let operation = r.ue()?;
        codes.push(operation);
        if operation == 0 {
            return Ok(codes);
        }
        if [1, 2, 3, 4, 6].contains(&operation) {
            codes.push(r.ue()?);
        }
        if operation == 3 {
            codes.push(r.ue()?);
        }
        ensure!(codes.len() < MAX_OPERATIONS, "bad reference marking");
    }
}

/// pred_weight_table, which the goggles' PPS has no room for
fn skip_weights(r: &mut BitReader, refs: u32) -> Result<()> {
    r.ue()?;
    r.ue()?;
    for _ in 0..refs {
        if r.bit()? == 1 {
            r.se()?;
            r.se()?;
        }
        if r.bit()? == 1 {
            for _ in 0..4 {
                r.se()?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "slice.test.rs"]
mod tests;
