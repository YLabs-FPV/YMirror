use super::*;
use crate::output::duml::{build, wrap};

const FROM_GOGGLES: u16 = 0x7530;
const RESPONSE: u8 = 0xC0;

fn reply(flags: u8, cmd_set: u8, cmd_id: u8, payload: &[u8]) -> Vec<u8> {
    wrap(
        FROM_GOGGLES,
        &build(0x02, 1, flags, cmd_set, cmd_id, payload),
    )
}

#[test]
fn counts_ping_acknowledgements_apart_from_other_traffic() {
    let counters = Arc::new(Counters::default());
    let mut replies = Replies::new(Arc::clone(&counters));
    replies.push(&reply(RESPONSE, 0, 0, &[0; 7]));
    replies.push(&reply(RESPONSE, 0, 0, &[0; 7]));
    replies.push(&reply(RESPONSE, 0x0B, 0x1A, &[0]));
    // A status push of the goggles' own
    replies.push(&reply(0x00, 0x09, 0x08, &[0x80]));
    assert_eq!(counters.take(), (2, 4));
    assert_eq!(counters.take(), (0, 0));
}

#[test]
fn counts_a_start_only_when_it_was_accepted() {
    let counters = Arc::new(Counters::default());
    let mut replies = Replies::new(Arc::clone(&counters));
    replies.push(&reply(RESPONSE, 0x0B, 0x1A, &[0xD6]));
    assert_eq!(counters.starts_accepted(), 0);
    replies.push(&reply(RESPONSE, 0x0B, 0x1A, &[0]));
    replies.push(&reply(RESPONSE, 0, 0, &[0; 7]));
    assert_eq!(counters.starts_accepted(), 1);
    assert_eq!(counters.pings_answered(), 1);
    // Taking the others for the log leaves these
    counters.take();
    assert_eq!(counters.pings_answered(), 1);
}

#[test]
fn a_reply_split_across_reads_still_counts() {
    let counters = Arc::new(Counters::default());
    let mut replies = Replies::new(Arc::clone(&counters));
    let bytes = reply(RESPONSE, 0, 0, &[0; 7]);
    let (head, tail) = bytes.split_at(9);
    replies.push(head);
    assert_eq!(counters.take(), (0, 0));
    replies.push(tail);
    assert_eq!(counters.take(), (1, 1));
}

#[test]
fn reads_the_firmware_version_out_of_its_reply() {
    let bytes = build(0x02, 1, RESPONSE, 0, 0xFF, b"\0E3T ZV901 AC\0\0junk");
    let frame = Frame::parse(&bytes).unwrap();
    assert_eq!(describe(&frame), "firmware E3T ZV901 AC");
}

#[test]
fn traces_a_frame_only_when_it_differs_from_the_last_of_its_kind() {
    let mut trace = Trace::new();
    let mut changed = |flags: u8, cmd_id: u8, payload: &[u8]| {
        let bytes = build(0x02, 1, flags, 0x0B, cmd_id, payload);
        trace.changed(&Frame::parse(&bytes).unwrap())
    };
    assert!(changed(0x00, 0x51, &[1, 0]));
    assert!(!changed(0x00, 0x51, &[1, 0]));
    assert!(changed(0x00, 0x51, &[2, 0]));
    // Another command, and an acknowledgement of the same one
    assert!(changed(0x00, 0x1A, &[2, 0]));
    assert!(changed(RESPONSE, 0x51, &[2, 0]));
}
