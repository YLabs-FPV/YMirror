use super::*;

#[test]
fn checksums_match_the_reference() {
    assert_eq!(calc_crc8(&[0x55, 0x13, 0x04]), 0x03);
    assert_eq!(calc_crc16(b"123456789"), 0x7109);
}

#[test]
fn builds_the_ping_byte_for_byte() {
    let ping = build(0x1C, 0x0200, FLAGS_REQUEST, 0, 0, &[0, 0, 0x20, 0, 0, 0]);
    assert_eq!(hex(&ping), "55130403021c00024000000000200000003372");
    assert_eq!(
        hex(&wrap(COMMAND_PORT, &ping)),
        "55cc49571300000055130403021c00024000000000200000003372"
    );
}

#[test]
fn reads_back_what_it_builds() {
    let bytes = build(0x1C, 0x1234, 0xC0, 0x0B, 0x1A, &[0xD6]);
    let frame = Frame::parse(&bytes).unwrap();
    assert_eq!(
        frame,
        Frame {
            src: APP,
            seq: 0x1234,
            flags: 0xC0,
            cmd_set: 0x0B,
            cmd_id: 0x1A,
            payload: &[0xD6],
        }
    );
    assert!(frame.is_response());
    assert!(Frame::parse(&bytes[..10]).is_none());
}

#[test]
fn unwraps_payloads_split_across_reads() {
    let stream = [
        &[0xAA, 0x55][..],
        &wrap(0x7530, &[1, 2, 3]),
        &wrap(0x7530, &[4]),
    ]
    .concat();
    let mut unwrapper = Unwrapper::default();
    let mut out = Vec::new();
    for chunk in stream.chunks(3) {
        unwrapper.push(chunk);
        while let Some(payload) = unwrapper.next_payload() {
            out.push(payload);
        }
    }
    assert_eq!(out, [vec![1, 2, 3], vec![4]]);
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
