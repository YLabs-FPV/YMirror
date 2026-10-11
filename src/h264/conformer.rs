use anyhow::Result;

use super::params::{Pps, Sps, compare};
use super::slice::Rewrite;
use super::{DJI_PPS, DJI_SPS, IDR, PPS, SLICE, SPS, START_CODE, kind};

pub struct Picture {
    /// Annex B, with the goggles' parameter sets ahead of a keyframe
    pub data: Vec<u8>,
    pub keyframe: bool,
}

/// Turns the encoder's pictures into ones the goggles' decoder takes: their
/// parameter sets, slice headers to match, nothing but slices
pub struct Conformer {
    dji_sps: Sps,
    dji_pps: Pps,
    sps_nal: Option<Vec<u8>>,
    pps_nal: Option<Vec<u8>>,
    /// The encoder's own, once they have arrived and been accepted
    source: Option<(Sps, Pps)>,
    keyframes: u32,
    warned_slices: bool,
    /// What was found wrong with the source, for whoever sent it
    complaints: Vec<Complaint>,
}

/// Something wrong with a source: whether it can't be shown at all, and why
pub type Complaint = (bool, String);

impl Conformer {
    pub fn new() -> Self {
        Self {
            dji_sps: Sps::parse(DJI_SPS).expect("the built-in SPS"),
            dji_pps: Pps::parse(DJI_PPS).expect("the built-in PPS"),
            sps_nal: None,
            pps_nal: None,
            source: None,
            keyframes: 0,
            warned_slices: false,
            complaints: Vec::new(),
        }
    }

    /// What has been found wrong with the source since this was last asked
    pub fn take_complaints(&mut self) -> Vec<Complaint> {
        std::mem::take(&mut self.complaints)
    }

    /// The encoder's parameter sets, from the stream's header or from
    /// between its pictures. Checked once per change
    pub fn set_params(&mut self, sps: Option<&[u8]>, pps: Option<&[u8]>) {
        if sps == self.sps_nal.as_deref() && pps == self.pps_nal.as_deref() {
            return;
        }
        self.sps_nal = sps.map(<[u8]>::to_vec);
        self.pps_nal = pps.map(<[u8]>::to_vec);
        self.source = None;
        let (Some(sps), Some(pps)) = (sps, pps) else {
            return;
        };
        match self.check(sps, pps) {
            Ok(source) => self.source = source,
            Err(e) => {
                eprintln!("[video] can't read the source's parameter sets: {e}");
                let complaint = format!("can't read the parameter sets: {e}");
                self.complaints.push((true, complaint));
            }
        }
    }

    fn check(&mut self, sps: &[u8], pps: &[u8]) -> Result<Option<(Sps, Pps)>> {
        let (sps, pps) = (Sps::parse(sps)?, Pps::parse(pps)?);
        let verdict = compare(&sps, &pps, &self.dji_sps, &self.dji_pps);
        for warning in &verdict.warnings {
            eprintln!("[video] warning: {warning}");
            self.complaints.push((false, warning.clone()));
        }
        for reason in &verdict.fatal {
            eprintln!("[video] the goggles can't show this source: {reason}");
            self.complaints.push((true, reason.clone()));
        }
        if !verdict.fatal.is_empty() {
            eprintln!("[video] dropping it until the encoder settings change");
            return Ok(None);
        }
        println!(
            "[video] source accepted: {}x{}, profile {}, {} reference frame(s)",
            sps.width * 16,
            sps.height * 16,
            sps.profile,
            sps.ref_frames
        );
        Ok(Some((sps, pps)))
    }

    /// None while the source is unusable, or for a picture that can't be read
    pub fn conform(&mut self, nals: &[Vec<u8>]) -> Option<Picture> {
        for nal in nals {
            match kind(nal) {
                SPS => self.set_params(Some(nal), self.pps_nal.clone().as_deref()),
                PPS => self.set_params(self.sps_nal.clone().as_deref(), Some(nal)),
                _ => {}
            }
        }
        let (sps, pps) = self.source.clone()?;
        let rewrite = Rewrite {
            sps: &sps,
            pps: &pps,
            dji_sps: &self.dji_sps,
            dji_pps: &self.dji_pps,
        };

        let mut data = Vec::new();
        let mut keyframe = false;
        // Everything else (SEI, delimiters, filler) the goggles' own
        // stream doesn't have
        for nal in nals.iter().filter(|nal| [SLICE, IDR].contains(&kind(nal))) {
            if !data.is_empty() && !self.warned_slices {
                self.warned_slices = true;
                eprintln!("[video] warning: several slices per picture: set slices=1");
            }
            let is_idr = kind(nal) == IDR;
            if is_idr && !keyframe {
                keyframe = true;
                self.keyframes += 1;
                data.extend_from_slice(&[&START_CODE[..], DJI_SPS, &START_CODE, DJI_PPS].concat());
            }
            // The goggles' encoder numbers its keyframes 1, 2, 0, 1, ...
            // and marks them more important than the pictures between
            let (ref_idc, idr_pic_id) = match (is_idr, nal[0] >> 5 & 3) {
                (true, _) => (3, Some(self.keyframes % 3)),
                (false, 0) => (0, None),
                (false, _) => (1, None),
            };
            match rewrite.slice(nal, ref_idc, idr_pic_id) {
                Ok(slice) => {
                    data.extend_from_slice(&START_CODE);
                    data.extend_from_slice(&slice);
                }
                Err(e) => {
                    eprintln!("[video] dropping a picture: {e}");
                    return None;
                }
            }
        }
        (!data.is_empty()).then_some(Picture { data, keyframe })
    }
}

#[cfg(test)]
#[path = "conformer.test.rs"]
mod tests;
