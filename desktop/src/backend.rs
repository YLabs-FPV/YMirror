//! Capture and encode, behind one trait. A backend hands the sender whole
//! pictures; how they are made — a child ffmpeg, a native encoder — is its own
//! business. The FLV reader and the Annex B assembler here are shared by every
//! backend that gets its pictures out of ffmpeg.

pub mod ffmpeg;
pub mod file;
pub mod flv;

use anyhow::Result;

/// One picture's NAL units, in order, without start codes.
pub type Nals = Vec<Vec<u8>>;

/// A whole access unit, ready to send.
pub struct Picture {
    /// Annex B, with SPS and PPS ahead of the slice on a keyframe
    pub data: Vec<u8>,
    pub keyframe: bool,
    /// Milliseconds on a forward clock, taken when the picture was captured
    pub timestamp: u32,
}

/// What the sender needs of a capture-and-encode pipeline. Construction is
/// each backend's own affair (it takes different settings); this is only the
/// running interface.
pub trait Backend {
    /// Blocks until the next whole picture, or errs when the pipeline ends.
    fn next_picture(&mut self) -> Result<Picture>;

    /// Asks for the next picture to be a keyframe. False when the backend
    /// can't oblige; the sender then leans on a short keyframe interval.
    fn request_keyframe(&mut self) -> bool;

    /// Changes the target bitrate. False when the backend can't while running.
    fn set_bitrate(&mut self, bits_per_second: u32) -> bool;

    /// With intra refresh, the encoder's one keyframe, to start a decoder
    /// anywhere in the stream: the refresh repairs the picture within a GOP
    fn primer(&self) -> Option<Vec<u8>> {
        None
    }
}

const NAL_IDR: u8 = 5;
const NAL_SPS: u8 = 7;
const NAL_PPS: u8 = 8;

fn nal_type(nal: &[u8]) -> u8 {
    nal.first().map_or(0, |b| b & 0x1F)
}

/// Builds Annex B access units from the pieces ffmpeg's FLV hands over. It
/// remembers the parameter sets from the configuration record and puts them in
/// front of every keyframe, as the goggles need to start decoding there.
#[derive(Default)]
pub struct Assembler {
    sps: Option<Vec<u8>>,
    pps: Option<Vec<u8>>,
}

impl Assembler {
    pub fn new() -> Self {
        Self::default()
    }

    /// Keeps whichever parameter sets a configuration record carries.
    pub fn config(&mut self, sps: Option<Vec<u8>>, pps: Option<Vec<u8>>) {
        if sps.is_some() {
            self.sps = sps;
        }
        if pps.is_some() {
            self.pps = pps;
        }
    }

    /// Joins a frame's NAL units into one access unit, each behind a 4-byte
    /// start code. A frame with an IDR slice is a keyframe and gets the stored
    /// SPS and PPS ahead of it, unless it already carries its own. None when
    /// the frame has no NAL units.
    pub fn assemble(&self, nals: &Nals) -> Option<(bool, Vec<u8>)> {
        if nals.is_empty() {
            return None;
        }
        let keyframe = nals.iter().any(|n| nal_type(n) == NAL_IDR);
        let mut out = Vec::new();
        if keyframe {
            let present = |t| nals.iter().any(|n| nal_type(n) == t);
            if !present(NAL_SPS)
                && let Some(sps) = &self.sps
            {
                append(&mut out, sps);
            }
            if !present(NAL_PPS)
                && let Some(pps) = &self.pps
            {
                append(&mut out, pps);
            }
        }
        for nal in nals {
            append(&mut out, nal);
        }
        Some((keyframe, out))
    }
}

fn append(out: &mut Vec<u8>, nal: &[u8]) {
    out.extend_from_slice(&[0, 0, 0, 1]);
    out.extend_from_slice(nal);
}

#[cfg(test)]
#[path = "backend.test.rs"]
mod tests;
