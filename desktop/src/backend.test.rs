use super::*;

const START: &[u8] = &[0, 0, 0, 1];

fn sps() -> Vec<u8> {
    vec![0x67, 0x64]
}
fn pps() -> Vec<u8> {
    vec![0x68, 0xEE]
}
fn idr() -> Vec<u8> {
    vec![0x65, 1, 2]
}
fn slice() -> Vec<u8> {
    vec![0x41, 7, 7]
}

#[test]
fn a_keyframe_gets_the_stored_parameter_sets_in_front() {
    let mut asm = Assembler::new();
    asm.config(Some(sps()), Some(pps()));
    let (keyframe, data) = asm.assemble(&vec![idr()]).unwrap();
    assert!(keyframe);
    assert_eq!(data, [START, &sps(), START, &pps(), START, &idr()].concat());
}

#[test]
fn a_non_keyframe_is_just_its_slice() {
    let mut asm = Assembler::new();
    asm.config(Some(sps()), Some(pps()));
    let (keyframe, data) = asm.assemble(&vec![slice()]).unwrap();
    assert!(!keyframe);
    assert_eq!(data, [START, &slice()].concat());
}

#[test]
fn parameter_sets_already_in_the_frame_are_not_doubled() {
    let asm = Assembler::new();
    let (keyframe, data) = asm.assemble(&vec![sps(), pps(), idr()]).unwrap();
    assert!(keyframe);
    assert_eq!(data, [START, &sps(), START, &pps(), START, &idr()].concat());
}

#[test]
fn a_frame_without_nal_units_makes_no_picture() {
    assert_eq!(Assembler::new().assemble(&vec![]), None);
}
