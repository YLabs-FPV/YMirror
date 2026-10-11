use super::duml::{VIDEO_PORT, calc_crc8, calc_crc16, wrap};

/// The most H.264 one packet carries. A bigger picture spans several
pub const MAX_CHUNK: usize = 65404;

const HEADER: usize = 59;

/// Where a packet sits in its picture
#[derive(Clone, Copy)]
pub struct Position {
    pub first: bool,
    pub last: bool,
}

/// One video packet, wrapped and ready to send: the header, the H.264 and
/// a CRC-16 over both. `sequence` counts packets, `timestamp` is in
/// milliseconds and shared by all packets of a picture
pub fn packet(chunk: &[u8], sequence: u32, timestamp: u32, at: Position) -> Vec<u8> {
    let mut h = [0u8; HEADER];
    h[0..3].copy_from_slice(&[0x55, 0x18, 0x08]);
    h[3..5].copy_from_slice(&((HEADER + chunk.len() + 2) as u16).to_le_bytes());
    h[5] = 0x60;
    h[7..9].copy_from_slice(&(sequence as u16).to_le_bytes());
    h[13] = 0x02;
    h[15] = 0x01;
    h[16] = 0x01;
    h[18] = 0x01;
    h[19] = 0x1C;
    h[22] = 0x09;
    h[24] = 0x0B;
    h[25] = 0x53;
    // Set on every packet of a picture that didn't fit in one
    h[28] = !(at.first && at.last) as u8;
    h[29] = at.last as u8;
    h[31..35].copy_from_slice(&sequence.to_le_bytes());
    h[35..39].copy_from_slice(&timestamp.to_le_bytes());
    h[39..43].copy_from_slice(&[0xFF; 4]);
    h[43] = 0x20;
    h[47..51].copy_from_slice(&(chunk.len() as u32).to_le_bytes());
    h[51] = at.first as u8;
    // A checksum of the header so far, in the middle of it. The goggles
    // show nothing if it's wrong
    h[23] = calc_crc8(&h[..23]);

    let mut inner = Vec::with_capacity(HEADER + chunk.len() + 2);
    inner.extend_from_slice(&h);
    inner.extend_from_slice(chunk);
    inner.extend_from_slice(&calc_crc16(&inner).to_le_bytes());
    wrap(VIDEO_PORT, &inner)
}

/// A picture as the packets that carry it
pub fn packets(picture: &[u8], first_sequence: u32, timestamp: u32) -> Vec<Vec<u8>> {
    let count = picture.len().div_ceil(MAX_CHUNK).max(1);
    (0..count)
        .map(|i| {
            let chunk = picture.chunks(MAX_CHUNK).nth(i).unwrap_or(&[]);
            let at = Position {
                first: i == 0,
                last: i == count - 1,
            };
            packet(chunk, first_sequence.wrapping_add(i as u32), timestamp, at)
        })
        .collect()
}

#[cfg(test)]
#[path = "video.test.rs"]
mod tests;
