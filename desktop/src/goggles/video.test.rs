use super::*;
use crate::goggles::duml::{PC, Reassembler};

fn packets(picture: &[u8], packetizer: &mut Packetizer) -> Vec<Packet> {
    let mut sequence = 100u16;
    let mut wire = Vec::new();
    packetizer.packetize(
        picture,
        1_794_000_000_123,
        || {
            sequence += 1;
            sequence
        },
        &mut wire,
    );
    Reassembler::default().push(&wire)
}

#[test]
fn leaves_978_picture_bytes_per_packet() {
    assert_eq!(CHUNK, 978);
}

#[test]
fn a_small_picture_is_one_fragment() {
    let mut packetizer = Packetizer::default();
    let got = packets(&[0, 0, 0, 1, 0x65, 0xAA], &mut packetizer);
    assert_eq!(got.len(), 1);
    let p = &got[0];
    assert_eq!((p.sender, p.receiver), (PC, SYSTEM));
    assert_eq!(p.command(), COMMAND);
    assert_eq!(p.ack, Ack::None);
    assert!(!p.response);
    assert_eq!(p.sequence, 101);

    let b = &p.body;
    // Not split, last, first
    assert_eq!(&b[..4], &[0, 0, 1, 0]);
    assert_eq!(b[24], 1);
    assert_eq!(&b[4..8], &0u32.to_le_bytes());
    // The timestamp the app's own code produces for this time
    assert_eq!(&b[8..16], &[0x7b, 0x94, 0xbb, 0xb2, 0xff, 0xff, 0xff, 0xff]);
    assert_eq!(&b[16..20], &32u32.to_le_bytes());
    assert_eq!(&b[20..24], &6u32.to_le_bytes());
    assert_eq!(&b[25..32], &[0; 7]);
    assert_eq!(&b[32..], &[0, 0, 0, 1, 0x65, 0xAA]);
}

#[test]
fn a_big_picture_is_split_and_flagged() {
    let picture: Vec<u8> = (0..CHUNK * 2 + 10).map(|i| i as u8).collect();
    let mut packetizer = Packetizer::default();
    let got = packets(&picture, &mut packetizer);
    assert_eq!(got.len(), 3);

    let flags: Vec<_> = got
        .iter()
        .map(|p| (p.body[1], p.body[2], p.body[24]))
        .collect();
    assert_eq!(flags, vec![(1, 0, 1), (1, 0, 0), (1, 1, 0)]);
    let counters: Vec<_> = got.iter().map(|p| p.body[4]).collect();
    assert_eq!(counters, vec![0, 1, 2]);
    let joined: Vec<u8> = got.iter().flat_map(|p| p.body[32..].to_vec()).collect();
    assert_eq!(joined, picture);
    assert!(
        got.iter()
            .all(|p| p.body.len() + duml::OVERHEAD <= duml::MAX_LENGTH)
    );
}

#[test]
fn fragments_are_numbered_across_pictures() {
    let mut packetizer = Packetizer::default();
    packets(&[1; CHUNK + 1], &mut packetizer);
    let next = packets(&[2; 4], &mut packetizer);
    assert_eq!(&next[0].body[4..8], &2u32.to_le_bytes());
}

#[test]
fn essentials_drops_sei_delimiters_and_filler() {
    let sps = [0, 0, 0, 1, 0x67, 0x64, 0x00, 0x2a];
    let pps = [0, 0, 0, 1, 0x68, 0xee];
    let idr = [0, 0, 0, 1, 0x65, 0x88, 0x00, 0x00, 0x00, 0x02];
    let mut picture = vec![0, 0, 0, 1, 0x09, 0xf0];
    picture.extend(sps);
    picture.extend([0, 0, 0, 1, 0x06, 0x05, 0x10]);
    picture.extend(pps);
    picture.extend(idr);
    picture.extend([0, 0, 0, 1, 0x0c, 0xff, 0xff]);

    let mut expected = sps.to_vec();
    expected.extend(pps);
    expected.extend(idr);
    assert_eq!(essentials(&picture), expected);
}
