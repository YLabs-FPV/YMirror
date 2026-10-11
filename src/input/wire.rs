use super::Frame;

pub const HELLO: u8 = 0x01;
pub const PICTURE: u8 = 0x02;
const WELCOME: u8 = 0x81;
const STATUS: u8 = 0x82;
const NEED_KEYFRAME: u8 = 0x83;
const NOTICE: u8 = 0x84;

const VERSION: u16 = 1;
const MAGIC: &[u8] = b"YMIR";
/// The type and the body's length
const HEADER: usize = 5;
/// No picture is anywhere near this; a longer body is a stream gone wrong
const MAX_BODY: usize = 4 << 20;
/// A picture's flags and timestamp, ahead of its H.264
const PICTURE_HEADER: usize = 5;

/// What the goggles are doing with the video, as a sender is told
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum State {
    NoGoggles = 0,
    /// There, but not in their simulator
    Waiting = 1,
    Showing = 2,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Level {
    Warning = 1,
    Fatal = 2,
}

fn message(kind: u8, body: &[u8]) -> Vec<u8> {
    let mut message = vec![kind];
    message.extend_from_slice(&(body.len() as u32).to_le_bytes());
    message.extend_from_slice(body);
    message
}

pub fn welcome() -> Vec<u8> {
    message(WELCOME, &VERSION.to_le_bytes())
}

pub fn status(state: State, shown: u32, skipped: u32) -> Vec<u8> {
    let mut body = vec![state as u8];
    body.extend_from_slice(&shown.to_le_bytes());
    body.extend_from_slice(&skipped.to_le_bytes());
    message(STATUS, &body)
}

pub fn need_keyframe() -> Vec<u8> {
    message(NEED_KEYFRAME, &[])
}

pub fn notice(level: Level, text: &str) -> Vec<u8> {
    message(NOTICE, &[&[level as u8][..], text.as_bytes()].concat())
}

/// How a sender introduces itself
#[derive(Debug, PartialEq)]
pub struct Hello {
    pub width: u16,
    pub height: u16,
    pub fps: u16,
    pub name: String,
}

impl Hello {
    /// The reason, for the sender, when it isn't one we can talk to
    pub fn parse(body: &[u8]) -> Result<Self, String> {
        let field = |at: usize| Some(u16::from_le_bytes([*body.get(at)?, *body.get(at + 1)?]));
        let fields = (field(4), field(6), field(8), field(10));
        let (Some(version), Some(width), Some(height), Some(fps)) = fields else {
            return Err("not a ymirror sender".into());
        };
        if &body[..4] != MAGIC {
            return Err("not a ymirror sender".into());
        }
        if version != VERSION {
            return Err(format!(
                "protocol version {version}, this ymirror speaks {VERSION}"
            ));
        }
        Ok(Self {
            width,
            height,
            fps,
            name: String::from_utf8_lossy(&body[12..]).into_owned(),
        })
    }
}

/// The NAL units of a Picture message. None when there aren't any
pub fn picture(body: &[u8]) -> Option<Frame> {
    let nals = split_annex_b(body.get(PICTURE_HEADER..)?);
    (!nals.is_empty()).then_some(nals)
}

/// Annex B taken apart at its start codes, of either length
fn split_annex_b(data: &[u8]) -> Frame {
    let mut starts = Vec::new();
    let mut i = 0;
    while i + 3 <= data.len() {
        if data[i..i + 3] == [0, 0, 1] {
            starts.push(i + 3);
            i += 3;
        } else {
            i += 1;
        }
    }
    let ends = starts.iter().skip(1).map(|next| next - 3);
    let ends = ends.chain([data.len()]);
    let mut nals = Vec::new();
    for (&start, end) in starts.iter().zip(ends) {
        // Zeros in front of a start code belong to it, not to the NAL
        // unit before, which never ends in one
        let nal = &data[start..end];
        let len = nal.iter().rposition(|&b| b != 0).map_or(0, |last| last + 1);
        if len > 0 {
            nals.push(nal[..len].to_vec());
        }
    }
    nals
}

#[derive(Debug, PartialEq)]
pub struct TooLong;

/// Cuts a sender's byte stream into messages: a type and a body
#[derive(Default)]
pub struct Reader {
    buf: Vec<u8>,
}

impl Reader {
    pub fn push(&mut self, data: &[u8]) {
        self.buf.extend_from_slice(data);
    }

    pub fn next_message(&mut self) -> Result<Option<(u8, Vec<u8>)>, TooLong> {
        if self.buf.len() < HEADER {
            return Ok(None);
        }
        let length = u32::from_le_bytes([self.buf[1], self.buf[2], self.buf[3], self.buf[4]]);
        let end = HEADER + length as usize;
        if length as usize > MAX_BODY {
            return Err(TooLong);
        }
        if self.buf.len() < end {
            return Ok(None);
        }
        let kind = self.buf[0];
        let body = self.buf[HEADER..end].to_vec();
        self.buf.drain(..end);
        Ok(Some((kind, body)))
    }
}

#[cfg(test)]
#[path = "wire.test.rs"]
mod tests;
