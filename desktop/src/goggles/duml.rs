//! DUML V1 as the PC interface speaks it: no LogicLink wrapping

pub const OVERHEAD: usize = 13;
pub const MAX_LENGTH: usize = 1023;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Address {
    pub kind: u8,
    pub index: u8,
}

impl Address {
    pub const fn new(kind: u8, index: u8) -> Self {
        Self { kind, index }
    }

    fn byte(self) -> u8 {
        (self.kind & 0x1F) | (self.index << 5)
    }

    fn from_byte(byte: u8) -> Self {
        Self::new(byte & 0x1F, byte >> 5)
    }
}

/// Replies are routed by sender, and only this one's come back over USB
pub const PC: Address = Address::new(10, 1);
pub const GOGGLES: Address = Address::new(28, 0);
pub const SYSTEM: Address = Address::new(28, 1);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ack {
    None = 0,
    AfterExecution = 2,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Packet {
    pub sender: Address,
    pub receiver: Address,
    pub sequence: u16,
    pub response: bool,
    pub ack: Ack,
    pub command_set: u8,
    pub command_id: u8,
    pub body: Vec<u8>,
}

impl Packet {
    pub fn request(
        receiver: Address,
        sequence: u16,
        (command_set, command_id): (u8, u8),
        ack: Ack,
        body: &[u8],
    ) -> Self {
        Self {
            sender: PC,
            receiver,
            sequence,
            response: false,
            ack,
            command_set,
            command_id,
            body: body.to_vec(),
        }
    }

    pub fn command(&self) -> (u8, u8) {
        (self.command_set, self.command_id)
    }

    pub fn write_to(&self, out: &mut Vec<u8>) {
        let length = OVERHEAD + self.body.len();
        assert!(length <= MAX_LENGTH, "a {length}-byte DUML packet");
        let start = out.len();
        out.extend_from_slice(&[0x55, length as u8, (length >> 8) as u8 | 1 << 2]);
        out.push(crc8(&out[start..]));
        out.extend_from_slice(&[self.sender.byte(), self.receiver.byte()]);
        out.extend_from_slice(&self.sequence.to_le_bytes());
        out.push(u8::from(self.response) << 7 | (self.ack as u8) << 5);
        out.extend_from_slice(&[self.command_set, self.command_id]);
        out.extend_from_slice(&self.body);
        let crc = crc16(&out[start..]);
        out.extend_from_slice(&crc.to_le_bytes());
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(OVERHEAD + self.body.len());
        self.write_to(&mut out);
        out
    }

    pub fn decode(data: &[u8]) -> Option<Self> {
        if header_length(data)? != data.len() {
            return None;
        }
        let (body, crc) = data.split_at(data.len() - 2);
        if crc16(body).to_le_bytes() != crc {
            return None;
        }
        let ack = match (data[8] >> 5) & 3 {
            0 => Ack::None,
            _ => Ack::AfterExecution,
        };
        Some(Self {
            sender: Address::from_byte(data[4]),
            receiver: Address::from_byte(data[5]),
            sequence: u16::from_le_bytes([data[6], data[7]]),
            response: data[8] & 0x80 != 0,
            ack,
            command_set: data[9],
            command_id: data[10],
            body: data[11..data.len() - 2].to_vec(),
        })
    }
}

fn header_length(data: &[u8]) -> Option<usize> {
    if data.len() < 4 || data[0] != 0x55 || data[2] >> 2 != 1 || crc8(&data[..3]) != data[3] {
        return None;
    }
    let length = usize::from(data[1]) | usize::from(data[2] & 3) << 8;
    (length >= OVERHEAD).then_some(length)
}

#[derive(Default)]
pub struct Reassembler {
    buffer: Vec<u8>,
}

impl Reassembler {
    pub fn push(&mut self, data: &[u8]) -> Vec<Packet> {
        self.buffer.extend_from_slice(data);
        let mut packets = Vec::new();
        let mut at = 0;
        while at < self.buffer.len() {
            let rest = &self.buffer[at..];
            if rest[0] != 0x55 {
                at += 1;
                continue;
            }
            if rest.len() < 4 {
                break;
            }
            let Some(length) = header_length(rest) else {
                at += 1;
                continue;
            };
            if rest.len() < length {
                break;
            }
            match Packet::decode(&rest[..length]) {
                Some(packet) => {
                    packets.push(packet);
                    at += length;
                }
                None => at += 1,
            }
        }
        self.buffer.drain(..at);
        packets
    }
}

pub fn crc8(data: &[u8]) -> u8 {
    data.iter()
        .fold(0x77, |crc, &byte| CRC8[usize::from(crc ^ byte)])
}

pub fn crc16(data: &[u8]) -> u16 {
    data.iter().fold(0x3692, |crc, &byte| {
        (crc >> 8) ^ CRC16[usize::from((crc as u8) ^ byte)]
    })
}

const CRC8: [u8; 256] = {
    let mut table = [0u8; 256];
    let mut i = 0;
    while i < 256 {
        let mut c = i as u8;
        let mut bit = 0;
        while bit < 8 {
            c = if c & 1 != 0 { (c >> 1) ^ 0x8C } else { c >> 1 };
            bit += 1;
        }
        table[i] = c;
        i += 1;
    }
    table
};

const CRC16: [u16; 256] = {
    let mut table = [0u16; 256];
    let mut i = 0;
    while i < 256 {
        let mut c = i as u16;
        let mut bit = 0;
        while bit < 8 {
            c = if c & 1 != 0 {
                (c >> 1) ^ 0x8408
            } else {
                c >> 1
            };
            bit += 1;
        }
        table[i] = c;
        i += 1;
    }
    table
};

#[cfg(test)]
#[path = "duml.test.rs"]
mod tests;
