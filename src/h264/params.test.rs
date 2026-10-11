use super::*;
use crate::h264::{DJI_PPS, DJI_SPS};

/// x264 at 1080p with the settings from the protocol guide
const X264_SPS: &[u8] = &[
    0x67, 0x64, 0x00, 0x2A, 0xAC, 0xB4, 0x03, 0xC0, 0x11, 0x3F, 0x2E, 0x02, 0xD4, 0x04, 0x04, 0x05,
    0x00, 0x00, 0x03, 0x00, 0x01, 0x00, 0x00, 0x03, 0x00, 0x78, 0x8F, 0x18, 0x32, 0xA0,
];
const X264_PPS: &[u8] = &[0x68, 0xEE, 0x3C, 0xB0];
/// OBS at its medium preset, which the goggles froze on
const THREE_REFS_SPS: &[u8] = &[
    0x67, 0x64, 0x00, 0x2A, 0xAC, 0x2B, 0x20, 0x0F, 0x00, 0x44, 0xFC, 0xB8, 0x0B, 0x50, 0x10, 0x10,
    0x14, 0x00, 0x00, 0x0F, 0xA0, 0x00, 0x07, 0x53, 0x03, 0x80,
];

/// An RTX 4070 told to keep one reference frame: it declares two
const NVENC_SPS: &[u8] = &[
    0x67, 0x64, 0x00, 0x2A, 0xAC, 0x2B, 0x60, 0x3C, 0x01, 0x13, 0xF2, 0xE0, 0x22, 0x00, 0x00, 0x07,
    0xD0, 0x00, 0x03, 0xA9, 0x81, 0xC0, 0x00, 0x00, 0x2D, 0xC6, 0xC0, 0x00, 0x02, 0xDC, 0x6C, 0x37,
    0x79, 0x44, 0x7C, 0x70, 0xAB, 0x80,
];
/// VideoToolbox on an M3
const VIDEOTOOLBOX_SPS: &[u8] = &[
    0x27, 0x64, 0x00, 0x28, 0xAC, 0x56, 0x80, 0x78, 0x02, 0x27, 0xE5, 0x40,
];

fn dji() -> (Sps, Pps) {
    (Sps::parse(DJI_SPS).unwrap(), Pps::parse(DJI_PPS).unwrap())
}

#[test]
fn reads_the_goggles_own_parameter_sets() {
    let (sps, pps) = dji();
    assert_eq!(
        sps,
        Sps {
            profile: 100,
            frame_num_bits: 4,
            poc_type: 2,
            poc_lsb_bits: 0,
            ref_frames: 1,
            width: 120,
            height: 68,
            progressive: true,
        }
    );
    assert_eq!(
        pps,
        Pps {
            cabac: true,
            bottom_field_poc: false,
            default_refs: 1,
            weighted_pred: false,
            init_qp: 29,
            chroma_qp_offset: 0,
            second_chroma_qp_offset: 0,
            deblocking_control: false,
            constrained_intra: false,
            transform_8x8: true,
        }
    );
}

#[test]
fn a_matching_encoder_passes() {
    let (dji_sps, dji_pps) = dji();
    let sps = Sps::parse(X264_SPS).unwrap();
    let pps = Pps::parse(X264_PPS).unwrap();
    assert_eq!((pps.init_qp, pps.deblocking_control), (26, true));
    assert_eq!(compare(&sps, &pps, &dji_sps, &dji_pps), Verdict::default());
}

#[test]
fn more_than_one_reference_frame_is_refused() {
    let (dji_sps, dji_pps) = dji();
    let sps = Sps::parse(THREE_REFS_SPS).unwrap();
    assert_eq!((sps.ref_frames, sps.frame_num_bits), (3, 8));
    let pps = Pps {
        default_refs: 3,
        ..dji_pps.clone()
    };
    let verdict = compare(&sps, &pps, &dji_sps, &dji_pps);
    assert_eq!(verdict.fatal.len(), 1);
    assert!(verdict.fatal[0].contains("ref=1"));
}

#[test]
fn keeping_more_frames_than_are_used_is_fine() {
    let (dji_sps, dji_pps) = dji();
    let sps = Sps::parse(NVENC_SPS).unwrap();
    assert_eq!((sps.ref_frames, sps.poc_type), (2, 2));
    assert_eq!(
        compare(&sps, &dji_pps, &dji_sps, &dji_pps),
        Verdict::default()
    );
}

#[test]
fn picture_order_spelled_out_in_the_slices_is_accepted() {
    let (dji_sps, dji_pps) = dji();
    let sps = Sps::parse(VIDEOTOOLBOX_SPS).unwrap();
    assert_eq!(
        (sps.poc_type, sps.poc_lsb_bits, sps.frame_num_bits),
        (0, 6, 5)
    );
    assert_eq!((sps.ref_frames, sps.width, sps.height), (1, 120, 68));
    assert_eq!(
        compare(&sps, &dji_pps, &dji_sps, &dji_pps),
        Verdict::default()
    );

    let pps = Pps {
        bottom_field_poc: true,
        ..dji_pps.clone()
    };
    assert_eq!(compare(&sps, &pps, &dji_sps, &dji_pps).fatal.len(), 1);
    let sps = Sps {
        poc_type: 1,
        ..dji_sps.clone()
    };
    assert_eq!(compare(&sps, &dji_pps, &dji_sps, &dji_pps).fatal.len(), 1);
}

#[test]
fn the_wrong_size_and_coding_are_refused() {
    let (dji_sps, dji_pps) = dji();
    let sps = Sps {
        width: 80,
        height: 45,
        ..dji_sps.clone()
    };
    let pps = Pps {
        cabac: false,
        transform_8x8: false,
        weighted_pred: true,
        ..dji_pps.clone()
    };
    let verdict = compare(&sps, &pps, &dji_sps, &dji_pps);
    assert_eq!(verdict.fatal.len(), 3);
    assert_eq!(verdict.warnings.len(), 1);
}
