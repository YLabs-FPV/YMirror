//! The messages of `docs/LINK_PROTOCOL.md`, encoded and decoded. Both
//! directions live here: the sender writes Hello, Picture and Alive and reads
//! the Pi's replies; the stand-in receiver does the opposite. One module so
//! the two sides can never drift apart.

pub const HELLO: u8 = 0x01;
pub const PICTURE: u8 = 0x02;
pub const ALIVE: u8 = 0x03;
pub const WELCOME: u8 = 0x81;
pub const STATUS: u8 = 0x82;
pub const NEED_KEYFRAME: u8 = 0x83;
pub const NOTICE: u8 = 0x84;

pub const VERSION: u16 = 1;
const MAGIC: &[u8] = b"YMIR";
/// The type byte and the body's length
const HEADER: usize = 5;
/// A body longer than this is a stream gone wrong; the connection closes
const MAX_BODY: usize = 4 << 20;

/// What the goggles are doing with the video, as the Pi reports it
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum State {
    NoGoggles = 0,
    /// There, but not in their simulator: nothing is shown
    Waiting = 1,
    Showing = 2,
}

impl State {
    fn from(byte: u8) -> Option<Self> {
        match byte {
            0 => Some(Self::NoGoggles),
            1 => Some(Self::Waiting),
            2 => Some(Self::Showing),
            _ => None,
        }
    }
}

/// How serious a Notice is. Info and warning are shown; after a fatal one the
/// Pi closes the connection.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Level {
    Info = 0,
    Warning = 1,
    Fatal = 2,
}

impl Level {
    fn from(byte: u8) -> Self {
        match byte {
            0 => Self::Info,
            1 => Self::Warning,
            // Anything a later version invents is treated as the worst
            _ => Self::Fatal,
        }
    }
}

fn message(kind: u8, body: &[u8]) -> Vec<u8> {
    let mut message = Vec::with_capacity(HEADER + body.len());
    message.push(kind);
    message.extend_from_slice(&(body.len() as u32).to_le_bytes());
    message.extend_from_slice(body);
    message
}

// --- Sender → Pi ---

/// How a sender introduces itself. The name may be empty.
pub fn hello(width: u16, height: u16, fps: u16, name: &str) -> Vec<u8> {
    let mut body = Vec::new();
    body.extend_from_slice(MAGIC);
    body.extend_from_slice(&VERSION.to_le_bytes());
    body.extend_from_slice(&width.to_le_bytes());
    body.extend_from_slice(&height.to_le_bytes());
    body.extend_from_slice(&fps.to_le_bytes());
    body.extend_from_slice(name.as_bytes());
    message(HELLO, &body)
}

/// One whole access unit, Annex B, with SPS and PPS ahead of a keyframe. The
/// timestamp is milliseconds on a forward clock, taken when captured.
pub fn picture(keyframe: bool, timestamp: u32, data: &[u8]) -> Vec<u8> {
    let mut body = Vec::with_capacity(5 + data.len());
    body.push(if keyframe { 1 } else { 0 });
    body.extend_from_slice(&timestamp.to_le_bytes());
    body.extend_from_slice(data);
    message(PICTURE, &body)
}

/// Sent when there is nothing else to send, so the Pi knows we are still here.
pub fn alive() -> Vec<u8> {
    message(ALIVE, &[])
}

// --- Pi → sender (the stand-in receiver speaks these) ---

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

// --- Parsing bodies ---

#[derive(Debug, PartialEq)]
pub struct Hello {
    pub width: u16,
    pub height: u16,
    pub fps: u16,
    pub name: String,
}

impl Hello {
    /// The reason, as a string, when the body isn't a sender we can talk to.
    pub fn parse(body: &[u8]) -> Result<Self, String> {
        let field = |at: usize| Some(u16::from_le_bytes([*body.get(at)?, *body.get(at + 1)?]));
        let (Some(version), Some(width), Some(height), Some(fps)) =
            (field(4), field(6), field(8), field(10))
        else {
            return Err("not a ymirror sender".into());
        };
        if &body[..4] != MAGIC {
            return Err("not a ymirror sender".into());
        }
        if version != VERSION {
            return Err(format!(
                "protocol version {version}, this one speaks {VERSION}"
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

/// The keyframe flag, timestamp and Annex B bytes of a Picture body.
pub fn picture_parts(body: &[u8]) -> Option<(bool, u32, &[u8])> {
    let flags = *body.first()?;
    let timestamp =
        u32::from_le_bytes([*body.get(1)?, *body.get(2)?, *body.get(3)?, *body.get(4)?]);
    Some((flags & 1 != 0, timestamp, &body[5..]))
}

/// The version a Welcome announces, if the body holds one.
pub fn welcome_version(body: &[u8]) -> Option<u16> {
    Some(u16::from_le_bytes([*body.first()?, *body.get(1)?]))
}

/// The state and the running shown/skipped counts of a Status body.
pub fn status_parts(body: &[u8]) -> Option<(State, u32, u32)> {
    let state = State::from(*body.first()?)?;
    let shown = u32::from_le_bytes([*body.get(1)?, *body.get(2)?, *body.get(3)?, *body.get(4)?]);
    let skipped = u32::from_le_bytes([*body.get(5)?, *body.get(6)?, *body.get(7)?, *body.get(8)?]);
    Some((state, shown, skipped))
}

/// The level and text of a Notice body.
pub fn notice_parts(body: &[u8]) -> (Level, String) {
    let level = body.first().map_or(Level::Info, |&b| Level::from(b));
    let text = String::from_utf8_lossy(body.get(1..).unwrap_or_default()).into_owned();
    (level, text)
}

#[derive(Debug, PartialEq)]
pub struct TooLong;

/// Cuts a byte stream into messages: a type and a body. The same framing in
/// both directions, so either side uses it to read the other.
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
        if length as usize > MAX_BODY {
            return Err(TooLong);
        }
        let end = HEADER + length as usize;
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
