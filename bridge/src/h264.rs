pub mod bits;
pub mod conformer;
pub mod params;
pub mod slice;

pub const SLICE: u8 = 1;
pub const IDR: u8 = 5;
pub const SPS: u8 = 7;
pub const PPS: u8 = 8;

pub const START_CODE: [u8; 4] = [0, 0, 0, 1];

/// The parameter sets DJI's own app sends, and the only ones the goggles'
/// decoder is known to take. Every picture goes out under these
pub const DJI_SPS: &[u8] = &[
    0x67, 0x64, 0x00, 0x2A, 0xAC, 0xB4, 0x03, 0xC0, 0x11, 0x3F, 0x2C, 0xD4, 0x08, 0x08, 0x08, 0x1E,
    0x28, 0x55, 0x40,
];
pub const DJI_PPS: &[u8] = &[0x68, 0xEE, 0x0D, 0x8B];

/// nal_unit_type, the low 5 bits of the header byte
pub fn kind(nal: &[u8]) -> u8 {
    nal.first().map_or(0, |header| header & 0x1F)
}

pub fn is_keyframe(nals: &[Vec<u8>]) -> bool {
    nals.iter().any(|nal| kind(nal) == IDR)
}
