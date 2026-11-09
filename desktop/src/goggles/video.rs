//! Pictures cut into DUML packets, each with the fragment header DJI's
//! Virtual Flight app puts on its video

use super::duml::{self, Ack, Packet, SYSTEM};

pub const COMMAND: (u8, u8) = (0x0B, 0x53);
const HEADER: usize = 32;
pub const CHUNK: usize = duml::MAX_LENGTH - duml::OVERHEAD - HEADER;

#[derive(Default)]
pub struct Packetizer {
    fragments: u32,
}

impl Packetizer {
    pub fn packetize(
        &mut self,
        picture: &[u8],
        unix_ms: u64,
        mut sequence: impl FnMut() -> u16,
        out: &mut Vec<u8>,
    ) {
        let several = picture.len() > CHUNK;
        let count = picture.chunks(CHUNK).len();
        for (i, chunk) in picture.chunks(CHUNK).enumerate() {
            let mut body = Vec::with_capacity(HEADER + chunk.len());
            body.extend_from_slice(&[0, u8::from(several), u8::from(i + 1 == count), 0]);
            body.extend_from_slice(&self.fragments.to_le_bytes());
            body.extend_from_slice(&timestamp(unix_ms).to_le_bytes());
            body.extend_from_slice(&(HEADER as u32).to_le_bytes());
            body.extend_from_slice(&(chunk.len() as u32).to_le_bytes());
            body.push(u8::from(i == 0));
            body.extend_from_slice(&[0; 7]);
            body.extend_from_slice(chunk);
            Packet::request(SYSTEM, sequence(), COMMAND, Ack::None, &body).write_to(out);
            self.fragments = self.fragments.wrapping_add(1);
        }
    }
}

const NAL_SEI: u8 = 6;
const NAL_AUD: u8 = 9;
const NAL_FILLER: u8 = 12;

/// Without SEI, delimiters and filler, which only cost USB time
pub fn essentials(annex_b: &[u8]) -> Vec<u8> {
    let starts: Vec<usize> = annex_b
        .windows(4)
        .enumerate()
        .filter(|(_, w)| *w == [0, 0, 0, 1])
        .map(|(i, _)| i)
        .collect();
    let mut out = Vec::with_capacity(annex_b.len());
    for (n, &start) in starts.iter().enumerate() {
        let end = starts.get(n + 1).copied().unwrap_or(annex_b.len());
        let nal = &annex_b[start..end];
        let kind = nal.get(4).map_or(0, |b| b & 0x1F);
        if !matches!(kind, NAL_SEI | NAL_AUD | NAL_FILLER) {
            out.extend_from_slice(nal);
        }
    }
    out
}

/// As the app does: the low 32 bits of Unix milliseconds, sign-extended
fn timestamp(unix_ms: u64) -> i64 {
    i64::from(unix_ms as u32 as i32)
}

#[cfg(test)]
#[path = "video.test.rs"]
mod tests;
