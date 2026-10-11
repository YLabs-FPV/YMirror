use super::*;

#[test]
fn exp_golomb_round_trips() {
    let mut w = BitWriter::default();
    for value in [0, 1, 2, 7, 8, 255, 70_000] {
        w.ue(value);
    }
    for value in [0, 1, -1, 12, -13] {
        w.se(value);
    }
    w.bits(0b101, 3);
    let bytes = w.into_bytes();

    let mut r = BitReader::new(&bytes);
    for value in [0, 1, 2, 7, 8, 255, 70_000] {
        assert_eq!(r.ue().unwrap(), value);
    }
    for value in [0, 1, -1, 12, -13] {
        assert_eq!(r.se().unwrap(), value);
    }
    assert_eq!(r.bits(3).unwrap(), 0b101);
}

#[test]
fn aligning_adds_nothing_on_a_byte_boundary() {
    let mut w = BitWriter::default();
    w.bits(0xAB, 8);
    w.align();
    assert_eq!(w.into_bytes(), [0xAB]);

    let mut w = BitWriter::default();
    w.bits(0b10, 2);
    w.align();
    assert_eq!(w.into_bytes(), [0b1011_1111]);
}

#[test]
fn reading_past_the_end_is_an_error() {
    let mut r = BitReader::new(&[0xFF]);
    assert!(r.bits(8).is_ok());
    assert!(r.bit().is_err());
    assert!(BitReader::new(&[0, 0, 0, 0, 0]).ue().is_err());
}

#[test]
fn more_data_stops_at_the_stop_bit() {
    let mut r = BitReader::new(&[0b1010_0000, 0b1000_0000]);
    r.bits(3).unwrap();
    assert!(r.more_data());
    r.bits(5).unwrap();
    assert!(!r.more_data());
}

#[test]
fn escaping_round_trips() {
    let raw = [1, 0, 0, 0, 0, 1, 0, 0, 3, 0, 0, 2, 9];
    assert_eq!(unescape(&escape(&raw)), raw);
    assert_eq!(escape(&[0, 0, 0, 0, 1]), [0, 0, 3, 0, 0, 3, 1]);
    assert_eq!(unescape(&[7, 0, 0, 3, 1]), [7, 0, 0, 1]);
}
