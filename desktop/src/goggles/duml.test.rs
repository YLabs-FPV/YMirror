use super::*;

fn hex(s: &str) -> Vec<u8> {
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}

#[test]
fn checksums_match_the_known_check_values() {
    // docs/GOGGLES_PROTOCOL.md §3.3
    assert_eq!(crc8(&[0x55, 0x13, 0x04]), 0x03);
    assert_eq!(crc16(b"123456789"), 0x7109);
}

/// From DJI's own serializer, run under emulation, for the phone's address
#[test]
fn encodes_like_the_native_serializer() {
    let phone = Address::new(2, 0);
    let cases = [
        (
            GOGGLES,
            (0x00, 0x00),
            "000020000000",
            "55130403021c3412400000000020000000fb6d",
        ),
        (SYSTEM, (0x00, 0xFF), "00", "550e0466023c34124000ff00f8a1"),
        (
            GOGGLES,
            (0x0B, 0x1A),
            "01010000",
            "55110492021c3412400b1a0101000019bd",
        ),
    ];
    for (receiver, command, body, expected) in cases {
        let mut packet =
            Packet::request(receiver, 0x1234, command, Ack::AfterExecution, &hex(body));
        packet.sender = phone;
        assert_eq!(packet.encode(), hex(expected));
    }
}

#[test]
fn a_packet_survives_a_round_trip() {
    let packet = Packet::request(SYSTEM, 7, (0x0B, 0x53), Ack::None, &[1, 2, 3]);
    assert_eq!(Packet::decode(&packet.encode()), Some(packet));
}

#[test]
fn a_bad_checksum_is_rejected() {
    let mut bytes = Packet::request(GOGGLES, 1, (0, 0), Ack::AfterExecution, &[0; 6]).encode();
    let last = bytes.len() - 1;
    bytes[last] ^= 1;
    assert_eq!(Packet::decode(&bytes), None);
}

#[test]
fn reassembles_packets_cut_anywhere_and_skips_garbage() {
    let a = Packet::request(GOGGLES, 1, (0, 0), Ack::AfterExecution, &[0; 6]);
    let b = Packet::request(SYSTEM, 2, (0, 0xFF), Ack::AfterExecution, &[0]);
    let mut stream = vec![0x00, 0x55, 0x12];
    stream.extend(a.encode());
    stream.extend([0x55, 0xCC, 0x49, 0x57]);
    stream.extend(b.encode());

    for step in [1, 3, 7, stream.len()] {
        let mut reassembler = Reassembler::default();
        let mut got = Vec::new();
        for chunk in stream.chunks(step) {
            got.extend(reassembler.push(chunk));
        }
        assert_eq!(got, vec![a.clone(), b.clone()], "in {step}-byte reads");
    }
}

#[test]
fn a_packet_split_mid_header_waits_for_the_rest() {
    let packet = Packet::request(GOGGLES, 9, (0, 0), Ack::AfterExecution, &[0; 6]).encode();
    let mut reassembler = Reassembler::default();
    assert!(reassembler.push(&packet[..2]).is_empty());
    assert_eq!(reassembler.push(&packet[2..]).len(), 1);
}
