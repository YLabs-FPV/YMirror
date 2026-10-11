/// Carries our commands to the goggles
pub const COMMAND_PORT: u16 = 0x5749;
/// Carries the video, "Video Stream A"
pub const VIDEO_PORT: u16 = 0x574A;

/// Our own address on the bus, the phone app's
pub const APP: u8 = 0x02;

pub const FLAGS_REQUEST: u8 = 0x40;
const FLAGS_RESPONSE: u8 = 0x80;

const WRAPPER_MAGIC: [u8; 2] = [0x55, 0xCC];
const WRAPPER_HEADER: usize = 8;
/// A frame with no payload at all
const MIN_FRAME: usize = 13;

/// A decoded DUML frame from the goggles
#[derive(Debug, PartialEq)]
pub struct Frame<'a> {
    pub src: u8,
    pub seq: u16,
    pub flags: u8,
    pub cmd_set: u8,
    pub cmd_id: u8,
    pub payload: &'a [u8],
}

impl<'a> Frame<'a> {
    pub fn parse(bytes: &'a [u8]) -> Option<Self> {
        if bytes.len() < MIN_FRAME || bytes[0] != 0x55 {
            return None;
        }
        Some(Self {
            src: bytes[4],
            seq: u16::from_le_bytes([bytes[6], bytes[7]]),
            flags: bytes[8],
            cmd_set: bytes[9],
            cmd_id: bytes[10],
            payload: &bytes[11..bytes.len() - 2],
        })
    }

    pub fn is_response(&self) -> bool {
        self.flags & FLAGS_RESPONSE != 0
    }
}

// ---- CRC8: init 0x77, poly 0x8C (reflected) ----
pub fn calc_crc8(data: &[u8]) -> u8 {
    let mut crc: u8 = 0x77;
    for &b in data {
        crc ^= b;
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0x8C
            } else {
                crc >> 1
            };
        }
    }
    crc
}

const fn crc16_table() -> [u16; 256] {
    let mut table = [0u16; 256];
    let mut i = 0;
    while i < 256 {
        let mut crc = i as u16;
        let mut bit = 0;
        while bit < 8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0x8408
            } else {
                crc >> 1
            };
            bit += 1;
        }
        table[i] = crc;
        i += 1;
    }
    table
}

static CRC16_TABLE: [u16; 256] = crc16_table();

// ---- CRC16: init 0x3692, poly 0x8408 (reflected) ----
// By table: it runs over every byte of video
pub fn calc_crc16(data: &[u8]) -> u16 {
    let mut crc: u16 = 0x3692;
    for &b in data {
        crc = (crc >> 8) ^ CRC16_TABLE[((crc ^ b as u16) & 0xFF) as usize];
    }
    crc
}

/// A DUML frame from us to `dst`
pub fn build(dst: u8, seq: u16, flags: u8, cmd_set: u8, cmd_id: u8, payload: &[u8]) -> Vec<u8> {
    let len = MIN_FRAME + payload.len();
    // Version 1 in the top six bits, above the length's top two
    let mut frame = vec![0x55, len as u8, 0x04 | (len >> 8) as u8 & 0x03];
    frame.push(calc_crc8(&frame));
    frame.extend_from_slice(&[APP, dst]);
    frame.extend_from_slice(&seq.to_le_bytes());
    frame.extend_from_slice(&[flags, cmd_set, cmd_id]);
    frame.extend_from_slice(payload);
    frame.extend_from_slice(&calc_crc16(&frame).to_le_bytes());
    frame
}

/// The LogicLink wrapper that says which port a payload is for
pub fn wrap(port: u16, payload: &[u8]) -> Vec<u8> {
    let mut packet = Vec::with_capacity(WRAPPER_HEADER + payload.len());
    packet.extend_from_slice(&WRAPPER_MAGIC);
    packet.extend_from_slice(&port.to_le_bytes());
    packet.extend_from_slice(&(payload.len() as u16).to_le_bytes());
    packet.extend_from_slice(&[0, 0]);
    packet.extend_from_slice(payload);
    packet
}

/// Cuts the goggles' byte stream back into the payloads they wrapped
#[derive(Default)]
pub struct Unwrapper {
    buf: Vec<u8>,
}

impl Unwrapper {
    pub fn push(&mut self, data: &[u8]) {
        self.buf.extend_from_slice(data);
    }

    pub fn next_payload(&mut self) -> Option<Vec<u8>> {
        let Some(start) = self.buf.windows(2).position(|w| w == WRAPPER_MAGIC) else {
            // Nothing here, but the last byte may be half a magic
            let keep = self.buf.len().min(1);
            self.buf.drain(..self.buf.len() - keep);
            return None;
        };
        self.buf.drain(..start);
        if self.buf.len() < WRAPPER_HEADER {
            return None;
        }
        let end = WRAPPER_HEADER + u16::from_le_bytes([self.buf[4], self.buf[5]]) as usize;
        if self.buf.len() < end {
            return None;
        }
        let payload = self.buf[WRAPPER_HEADER..end].to_vec();
        self.buf.drain(..end);
        Some(payload)
    }
}

#[cfg(test)]
#[path = "duml.test.rs"]
mod tests;
