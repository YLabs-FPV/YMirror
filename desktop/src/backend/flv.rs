//! Takes ffmpeg's FLV output apart. FLV rather than raw H.264 because a tag is
//! exactly one picture, so a picture is complete the moment it arrives — in a
//! raw stream a picture is only known complete when the next one starts, a
//! frame of latency we can't spend. Adapted from the Pi's `bridge/src/input/flv.rs`,
//! which reads the same bytes from the other end.

use anyhow::{Result, bail};

use super::Nals;

const TAG_HEADER: usize = 11;
/// Each tag is followed by its own length again
const TAG_TRAILER: usize = 4;
const TAG_VIDEO: u8 = 9;
const CODEC_AVC: u8 = 7;

#[derive(Debug, PartialEq)]
pub enum Item {
    /// The encoder's parameter sets, sent ahead of the first picture
    Config {
        sps: Option<Vec<u8>>,
        pps: Option<Vec<u8>>,
    },
    /// One picture's NAL units, in order, without start codes
    Frame(Nals),
}

pub struct Reader {
    buf: Vec<u8>,
    started: bool,
    /// Bytes in each NAL's length prefix, as the config announces
    length_size: usize,
}

impl Default for Reader {
    fn default() -> Self {
        Self::new()
    }
}

impl Reader {
    pub fn new() -> Self {
        Self {
            buf: Vec::new(),
            started: false,
            length_size: 4,
        }
    }

    /// Everything complete in what has arrived so far
    pub fn push(&mut self, data: &[u8]) -> Result<Vec<Item>> {
        self.buf.extend_from_slice(data);
        let mut items = Vec::new();
        let mut pos = 0;
        if !self.started {
            if self.buf.len() < 13 {
                return Ok(items);
            }
            if !self.buf.starts_with(b"FLV") {
                bail!("the source isn't sending FLV");
            }
            pos = be(&self.buf[5..9]) + TAG_TRAILER;
            self.started = true;
        }
        while self.buf.len() >= pos + TAG_HEADER {
            let size = be(&self.buf[pos + 1..pos + 4]);
            let end = pos + TAG_HEADER + size;
            if self.buf.len() < end + TAG_TRAILER {
                break;
            }
            if self.buf[pos] == TAG_VIDEO {
                let body = self.buf[pos + TAG_HEADER..end].to_vec();
                items.extend(self.video(&body));
            }
            pos = end + TAG_TRAILER;
        }
        self.buf.drain(..pos.min(self.buf.len()));
        Ok(items)
    }

    fn video(&mut self, body: &[u8]) -> Option<Item> {
        // The top bit marks the newer header layout, which H.264 doesn't use
        if body.len() <= 5 || body[0] & 0x8F != CODEC_AVC {
            return None;
        }
        match body[1] {
            0 => Some(self.config(&body[5..])),
            1 => Some(Item::Frame(self.nals(&body[5..]))),
            _ => None,
        }
    }

    /// The AVCDecoderConfigurationRecord: a list of SPS, then a list of PPS
    fn config(&mut self, record: &[u8]) -> Item {
        let mut sets = [None, None];
        if record.len() > 5 {
            self.length_size = (record[4] & 3) as usize + 1;
            let mut pos = 5;
            for (set, mask) in sets.iter_mut().zip([0x1F, 0xFF]) {
                let Some(&count) = record.get(pos) else { break };
                pos += 1;
                for _ in 0..count & mask {
                    let Some(len) = record.get(pos..pos + 2).map(be) else {
                        break;
                    };
                    let end = (pos + 2 + len).min(record.len());
                    set.get_or_insert_with(|| record[pos + 2..end].to_vec());
                    pos += 2 + len;
                }
            }
        }
        let [sps, pps] = sets;
        Item::Config { sps, pps }
    }

    fn nals(&self, data: &[u8]) -> Nals {
        let mut nals = Vec::new();
        let mut pos = 0;
        while pos + self.length_size <= data.len() {
            let len = be(&data[pos..pos + self.length_size]);
            pos += self.length_size;
            let end = (pos + len).min(data.len());
            if len > 0 {
                nals.push(data[pos..end].to_vec());
            }
            pos += len;
        }
        nals
    }
}

fn be(bytes: &[u8]) -> usize {
    bytes.iter().fold(0, |n, &b| n << 8 | b as usize)
}

#[cfg(test)]
#[path = "flv.test.rs"]
mod tests;
