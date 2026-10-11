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
