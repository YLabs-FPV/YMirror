use super::*;

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn inner(packet: &[u8]) -> &[u8] {
    &packet[8..]
}

#[test]
fn matches_the_reference_packet_byte_for_byte() {
    let whole = Position {
        first: true,
        last: true,
    };
    let packet = packet(&[0, 0, 0, 1, 9, 0xF0], 7, 0x6B2F_1234, whole);
    assert_eq!(
        hex(&packet),
        "55cc4a5743000000\
         551808430060000700000000000200010100011c000009b20b5300000001000700000034122f6b\
         ffffffff20000000060000000100000000000000\
         0000000109f0\
         240f"
    );
}

#[test]
fn a_picture_that_fits_is_one_packet() {
    let out = packets(&[1; 1000], 5, 99);
    assert_eq!(out.len(), 1);
    let p = inner(&out[0]);
    assert_eq!((p[28], p[29], p[51]), (0, 1, 1));
}

#[test]
fn a_big_picture_is_split_and_flagged() {
    let picture = vec![7u8; MAX_CHUNK * 2 + 10];
    let out = packets(&picture, 40, 1234);
    assert_eq!(out.len(), 3);
    let flags: Vec<_> = out
        .iter()
        .map(|p| (inner(p)[28], inner(p)[29], inner(p)[51]))
        .collect();
    assert_eq!(flags, [(1, 0, 1), (1, 0, 0), (1, 1, 0)]);
    let sequences: Vec<_> = out.iter().map(|p| inner(p)[31]).collect();
    assert_eq!(sequences, [40, 41, 42]);
    let carried: usize = out.iter().map(|p| inner(p).len() - 59 - 2).sum();
    assert_eq!(carried, picture.len());
    // All of one picture, so all of one moment
    assert!(
        out.iter()
            .all(|p| inner(p)[35..39] == 1234u32.to_le_bytes())
    );
}

#[test]
fn both_checksums_cover_what_they_should() {
    let out = packets(&[3; 77], 1, 2);
    let p = inner(&out[0]);
    assert_eq!(p[23], calc_crc8(&p[..23]));
    let (body, crc) = p.split_at(p.len() - 2);
    assert_eq!(crc, calc_crc16(body).to_le_bytes());
}
