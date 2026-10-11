use anyhow::{Context, Result, ensure};

use super::bits::{BitReader, unescape};

/// Profiles whose SPS carries the chroma and bit depth fields
const HIGH_PROFILES: [u32; 13] = [100, 110, 122, 244, 44, 83, 86, 118, 128, 138, 139, 134, 135];

/// The SPS fields a slice header, or the picture behind it, depends on
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Sps {
    pub profile: u32,
    /// Bits in a slice's frame_num
    pub frame_num_bits: u32,
    pub poc_type: u32,
    /// Bits in a slice's pic_order_cnt_lsb, which only type 0 has
    pub poc_lsb_bits: u32,
    pub ref_frames: u32,
    /// Picture size in macroblocks
    pub width: u32,
    pub height: u32,
    pub progressive: bool,
}

impl Sps {
    pub fn parse(nal: &[u8]) -> Result<Self> {
        let payload = unescape(nal.get(1..).context("empty SPS")?);
        let mut r = BitReader::new(&payload);
        let mut sps = Self {
            profile: r.bits(8)?,
            ..Self::default()
        };
        r.bits(16)?;
        r.ue()?;
        if HIGH_PROFILES.contains(&sps.profile) {
            if r.ue()? == 3 {
                r.bit()?;
            }
            r.ue()?;
            r.ue()?;
            r.bit()?;
            ensure!(r.bit()? == 0, "scaling matrices aren't supported");
        }
        sps.frame_num_bits = r.ue()? + 4;
        sps.poc_type = r.ue()?;
        match sps.poc_type {
            0 => sps.poc_lsb_bits = r.ue()? + 4,
            // Its fields aren't worth reading: type 1 isn't acceptable
            1 => return Ok(sps),
            _ => {}
        }
        sps.ref_frames = r.ue()?;
        r.bit()?;
        sps.width = r.ue()? + 1;
        sps.height = r.ue()? + 1;
        sps.progressive = r.bit()? == 1;
        Ok(sps)
    }
}

/// The PPS fields a slice header, or the picture behind it, depends on
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Pps {
    pub cabac: bool,
    /// Slice headers carry a second picture order field
    pub bottom_field_poc: bool,
    /// References a P slice uses unless its header says otherwise
    pub default_refs: u32,
    pub weighted_pred: bool,
    pub init_qp: i32,
    pub chroma_qp_offset: i32,
    pub second_chroma_qp_offset: i32,
    /// Slice headers carry deblocking filter fields
    pub deblocking_control: bool,
    pub constrained_intra: bool,
    pub transform_8x8: bool,
}

impl Pps {
    pub fn parse(nal: &[u8]) -> Result<Self> {
        let payload = unescape(nal.get(1..).context("empty PPS")?);
        let mut r = BitReader::new(&payload);
        r.ue()?;
        r.ue()?;
        let cabac = r.bit()? == 1;
        let bottom_field_poc = r.bit()? == 1;
        r.ue()?;
        let default_refs = r.ue()? + 1;
        r.ue()?;
        let weighted_pred = r.bit()? == 1;
        r.bits(2)?;
        let init_qp = r.se()? + 26;
        r.se()?;
        let chroma_qp_offset = r.se()?;
        let mut pps = Self {
            cabac,
            bottom_field_poc,
            default_refs,
            weighted_pred,
            init_qp,
            chroma_qp_offset,
            second_chroma_qp_offset: chroma_qp_offset,
            deblocking_control: r.bit()? == 1,
            constrained_intra: r.bit()? == 1,
            transform_8x8: false,
        };
        r.bit()?;
        // High profile's extension, absent from older streams
        if r.more_data() {
            pps.transform_8x8 = r.bit()? == 1;
            if r.bit()? == 0 {
                pps.second_chroma_qp_offset = r.se()?;
            }
        }
        Ok(pps)
    }
}

/// Why a source can't be shown under the goggles' parameter sets, or can
/// but won't look right
#[derive(Debug, Default, PartialEq)]
pub struct Verdict {
    pub fatal: Vec<String>,
    pub warnings: Vec<String>,
}

/// Only slice headers get rewritten, so everything the picture data itself
/// depends on has to match what the goggles will assume
pub fn compare(sps: &Sps, pps: &Pps, dji_sps: &Sps, dji_pps: &Pps) -> Verdict {
    let mut v = Verdict::default();
    // The goggles' type works the order out from the frame numbers. Type 0
    // spells it out in each slice, which can be left out as long as
    // pictures are shown in the order they are sent
    if sps.poc_type == 1 || (sps.poc_type == 0 && pps.bottom_field_poc) {
        v.fatal
            .push("its picture order can't be expressed for the goggles: set bframes=0".into());
        return v;
    }
    if (sps.width, sps.height) != (dji_sps.width, dji_sps.height) || !sps.progressive {
        v.fatal.push(format!(
            "the picture is {}x{} coded, not {}x{} progressive: output 1920x1080",
            sps.width * 16,
            sps.height * 16,
            dji_sps.width * 16,
            dji_sps.height * 16
        ));
    }
    // An encoder may keep more than it uses, as NVENC does. What counts
    // is how many a slice predicts from, which each slice is checked for
    if pps.default_refs > dji_sps.ref_frames {
        v.fatal.push(format!(
            "pictures use {} reference frames, the goggles keep {}: set ref=1",
            pps.default_refs, dji_sps.ref_frames
        ));
    }
    if pps.cabac != dji_pps.cabac {
        v.fatal
            .push("it isn't CABAC coded: set cabac=1, profile high".into());
    }
    if pps.transform_8x8 != dji_pps.transform_8x8 {
        v.fatal
            .push("the 8x8 transform is off: set 8x8dct=1, profile high".into());
    }
    if pps.constrained_intra != dji_pps.constrained_intra {
        v.fatal.push("constrained intra prediction is on".into());
    }
    if pps.weighted_pred {
        v.warnings
            .push("weighted prediction is on, P-frames will smear: set weightp=0".into());
    }
    let offsets = (pps.chroma_qp_offset, pps.second_chroma_qp_offset);
    if offsets != (dji_pps.chroma_qp_offset, dji_pps.second_chroma_qp_offset) {
        v.warnings.push(format!(
            "chroma QP offsets {}/{}, colours will be slightly off: set psy=0 chroma-qp-offset=0",
            offsets.0, offsets.1
        ));
    }
    v
}

#[cfg(test)]
#[path = "params.test.rs"]
mod tests;
