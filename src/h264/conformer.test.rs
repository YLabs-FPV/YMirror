use super::*;
use crate::h264::bits::BitWriter;

const SEI: &[u8] = &[0x06, 5, 1, 0x80];

/// Slices the goggles' own parameter sets describe, so nothing about them
/// needs changing except what the conformer decides itself
fn slice(header: u8, slice_type: u32, frame_num: u32) -> Vec<u8> {
    let idr = header & 0x1F == IDR;
    let mut w = BitWriter::default();
    w.ue(0);
    w.ue(slice_type);
    w.ue(0);
    w.bits(frame_num, 4);
    if idr {
        w.ue(0);
        w.bits(0, 2);
    } else {
        w.bits(0, 3);
        w.ue(0);
    }
    w.se(0);
    w.align();
    [&[header][..], &w.into_bytes(), &[0x55, 0x66]].concat()
}

fn ready() -> Conformer {
    let mut conformer = Conformer::new();
    conformer.set_params(Some(DJI_SPS), Some(DJI_PPS));
    conformer
}

fn kinds(data: &[u8]) -> Vec<u8> {
    data.windows(5)
        .filter(|w| w[..4] == START_CODE)
        .map(|w| w[4])
        .collect()
}

#[test]
fn nothing_goes_out_before_the_parameter_sets_arrive() {
    let mut conformer = Conformer::new();
    assert!(conformer.conform(&[slice(0x65, 7, 0)]).is_none());
    // In-band ones count as well
    let frame = [DJI_SPS.to_vec(), DJI_PPS.to_vec(), slice(0x65, 7, 0)];
    assert!(conformer.conform(&frame).is_some());
}

#[test]
fn a_keyframe_leads_with_the_goggles_parameter_sets() {
    let frame = [SEI.to_vec(), slice(0x65, 7, 0)];
    let picture = ready().conform(&frame).unwrap();
    assert!(picture.keyframe);
    assert_eq!(kinds(&picture.data), [0x67, 0x68, 0x65]);
}

#[test]
fn other_pictures_are_the_slice_alone() {
    let mut conformer = ready();
    let picture = conformer
        .conform(&[SEI.to_vec(), slice(0x41, 5, 1)])
        .unwrap();
    assert!(!picture.keyframe);
    assert_eq!(kinds(&picture.data), [0x21]);
    assert!(conformer.conform(&[SEI.to_vec()]).is_none());
}

#[test]
fn keyframes_are_numbered_one_two_zero() {
    let mut conformer = ready();
    let ids: Vec<u8> = (0..4)
        .map(|_| {
            let picture = conformer.conform(&[slice(0x65, 7, 0)]).unwrap();
            // After the slice's header byte: first_mb "1", type 2 "011",
            // pps "1", frame_num "0000", then idr_pic_id
            let slice = &picture.data[picture.data.len() - 5..];
            (u16::from_be_bytes([slice[1], slice[2]]) >> 4) as u8 & 0x07
        })
        .collect();
    // ue(1) = 010, ue(2) = 011, ue(0) = 1xx
    assert_eq!(ids, [0b010, 0b011, 0b100, 0b010]);
}

#[test]
fn an_unusable_source_yields_nothing() {
    let mut conformer = Conformer::new();
    // Baseline profile, 1280x720
    let sps = [0x67, 0x42, 0xC0, 0x1F, 0xDA, 0x01, 0x40, 0x16, 0xE8, 0x40];
    conformer.set_params(Some(&sps), Some(DJI_PPS));
    assert!(conformer.conform(&[slice(0x65, 7, 0)]).is_none());
}
