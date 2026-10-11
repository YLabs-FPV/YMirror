use super::*;
use crate::h264::{DJI_PPS, DJI_SPS};

const DATA: &[u8] = &[0xDE, 0xAD, 0, 0, 1, 0xBE];

fn dji() -> (Sps, Pps) {
    (Sps::parse(DJI_SPS).unwrap(), Pps::parse(DJI_PPS).unwrap())
}

/// An encoder like x264: 8-bit frame numbers, QP 26, deblocking fields
fn x264() -> (Sps, Pps) {
    let (sps, pps) = dji();
    (
        Sps {
            frame_num_bits: 8,
            ..sps
        },
        Pps {
            init_qp: 26,
            deblocking_control: true,
            ..pps
        },
    )
}

fn nal(header: u8, fields: BitWriter) -> Vec<u8> {
    let mut fields = fields;
    fields.align();
    escape(&[&[header][..], &fields.into_bytes(), DATA].concat())
}

/// A P slice from x264: type 5, frame 37, QP delta +3, deblocking 0:0
fn p_slice() -> Vec<u8> {
    let mut w = BitWriter::default();
    w.ue(0);
    w.ue(5);
    w.ue(0);
    w.bits(37, 8);
    w.bit(0);
    w.bit(0);
    w.bit(0);
    w.ue(1);
    w.se(3);
    w.ue(0);
    w.se(0);
    w.se(0);
    nal(0x41, w)
}

fn idr_slice() -> Vec<u8> {
    let mut w = BitWriter::default();
    w.ue(0);
    w.ue(7);
    w.ue(0);
    w.bits(0, 8);
    w.ue(9);
    w.bits(0, 2);
    w.se(-2);
    w.ue(0);
    w.se(0);
    w.se(0);
    nal(0x65, w)
}

fn rewrite(nal: &[u8], ref_idc: u8, idr_pic_id: Option<u32>) -> Vec<u8> {
    let (sps, pps) = x264();
    let (dji_sps, dji_pps) = dji();
    let rewrite = Rewrite {
        sps: &sps,
        pps: &pps,
        dji_sps: &dji_sps,
        dji_pps: &dji_pps,
    };
    unescape(&rewrite.slice(nal, ref_idc, idr_pic_id).unwrap())
}

#[test]
fn a_p_slice_comes_out_the_way_the_goggles_write_theirs() {
    let out = rewrite(&p_slice(), 1, None);
    assert_eq!(out[0], 0x21);
    let mut r = BitReader::new(&out[1..]);
    assert_eq!(r.ue().unwrap(), 0);
    assert_eq!(r.ue().unwrap(), 0, "slice type without the +5");
    assert_eq!(r.ue().unwrap(), 0);
    assert_eq!(r.bits(4).unwrap(), 37 % 16, "frame number in 4 bits");
    assert_eq!(r.bits(3).unwrap(), 0, "override, reordering, marking");
    assert_eq!(r.ue().unwrap(), 1, "cabac_init_idc");
    assert_eq!(r.se().unwrap(), 3 + 26 - 29, "QP delta against QP 29");
    // No deblocking fields: the picture data follows at the byte boundary
    assert_eq!(&out[1 + r.position().div_ceil(8)..], DATA);
}

#[test]
fn an_idr_slice_gets_the_given_id_and_priority() {
    let out = rewrite(&idr_slice(), 3, Some(2));
    assert_eq!(out[0], 0x65);
    let mut r = BitReader::new(&out[1..]);
    assert_eq!(r.ue().unwrap(), 0);
    assert_eq!(r.ue().unwrap(), 2);
    assert_eq!(r.ue().unwrap(), 0);
    assert_eq!(r.bits(4).unwrap(), 0);
    assert_eq!(r.ue().unwrap(), 2, "idr_pic_id");
    assert_eq!(r.bits(2).unwrap(), 0);
    assert_eq!(r.se().unwrap(), -2 + 26 - 29);
    assert_eq!(&out[1 + r.position().div_ceil(8)..], DATA);
}

#[test]
fn the_goggles_own_slices_pass_through_unchanged() {
    let (dji_sps, dji_pps) = dji();
    let rewrite = Rewrite {
        sps: &dji_sps,
        pps: &dji_pps,
        dji_sps: &dji_sps,
        dji_pps: &dji_pps,
    };
    let mut w = BitWriter::default();
    w.ue(0);
    w.ue(0);
    w.ue(0);
    w.bits(5, 4);
    w.bits(0, 3);
    w.ue(0);
    w.se(2);
    let slice = nal(0x21, w);
    assert_eq!(rewrite.slice(&slice, 1, None).unwrap(), slice);
}

#[test]
fn a_truncated_slice_is_an_error() {
    let (sps, pps) = x264();
    let (dji_sps, dji_pps) = dji();
    let rewrite = Rewrite {
        sps: &sps,
        pps: &pps,
        dji_sps: &dji_sps,
        dji_pps: &dji_pps,
    };
    assert!(rewrite.slice(&[0x41, 0x88], 1, None).is_err());
    assert!(rewrite.slice(&[], 1, None).is_err());
}

/// A P slice as `source` would write it, predicting from `refs` frames
fn p_slice_for(source: &Sps, refs: u32, reordered: bool) -> Vec<u8> {
    let mut w = BitWriter::default();
    w.ue(0);
    w.ue(0);
    w.ue(0);
    w.bits(5, source.frame_num_bits);
    if source.poc_type == 0 {
        w.bits(10, source.poc_lsb_bits);
    }
    w.bit((refs > 1) as u32);
    if refs > 1 {
        w.ue(refs - 1);
    }
    w.bit(reordered as u32);
    if reordered {
        w.ue(0);
        w.ue(0);
        w.ue(3);
    }
    w.bit(0);
    w.ue(1);
    w.se(3);
    nal(0x21, w)
}

fn rewrite_from(source: &Sps, slice: &[u8]) -> Result<Vec<u8>> {
    let (dji_sps, dji_pps) = dji();
    let rewrite = Rewrite {
        sps: source,
        pps: &dji_pps,
        dji_sps: &dji_sps,
        dji_pps: &dji_pps,
    };
    rewrite.slice(slice, 1, None)
}

#[test]
fn picture_order_in_the_slice_is_left_out() {
    let (dji_sps, _) = dji();
    let videotoolbox = Sps {
        frame_num_bits: 5,
        poc_type: 0,
        poc_lsb_bits: 6,
        ..dji_sps.clone()
    };
    let slice = p_slice_for(&videotoolbox, 1, false);
    let expected = p_slice_for(&dji_sps, 1, false);
    assert_eq!(rewrite_from(&videotoolbox, &slice).unwrap(), expected);
}

#[test]
fn a_slice_may_only_predict_from_the_last_picture() {
    let (dji_sps, _) = dji();
    let nvenc = Sps {
        ref_frames: 2,
        ..dji_sps.clone()
    };
    // Keeping two is fine while only the last is used
    let slice = p_slice_for(&nvenc, 1, false);
    assert_eq!(rewrite_from(&nvenc, &slice).unwrap(), slice);
    assert!(rewrite_from(&nvenc, &p_slice_for(&nvenc, 2, false)).is_err());
    assert!(rewrite_from(&nvenc, &p_slice_for(&nvenc, 1, true)).is_err());
    // With one kept, a reordered list can only name that one
    assert!(rewrite_from(&dji_sps, &p_slice_for(&dji_sps, 1, true)).is_ok());
}

#[test]
fn a_b_frame_is_an_error() {
    let mut w = BitWriter::default();
    w.ue(0);
    w.ue(1);
    w.ue(0);
    let (dji_sps, _) = dji();
    assert!(rewrite_from(&dji_sps, &nal(0x01, w)).is_err());
}
