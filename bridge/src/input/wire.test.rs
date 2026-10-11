use super::*;

fn hex(text: &str) -> Vec<u8> {
    let digits: Vec<u8> = text.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    digits
        .chunks(2)
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
        .collect()
}

// The vectors of docs/LINK_PROTOCOL.md, section 4

#[test]
fn writes_its_messages_as_the_protocol_has_them() {
    assert_eq!(welcome(), hex("81 02000000 0100"));
    assert_eq!(
        status(State::Showing, 1000, 3),
        hex("82 09000000 02 e8030000 03000000")
    );
    assert_eq!(need_keyframe(), hex("83 00000000"));
    assert_eq!(notice(Level::Fatal, "no"), hex("84 03000000 02 6e6f"));
}

#[test]
fn reads_a_senders_messages() {
    let mut reader = Reader::default();
    reader.push(&hex("01 0e000000 594d4952 0100 8007 3804 3c00 7063"));
    reader.push(&hex("02 0b000000 01 04030201 0000000109f0"));
    reader.push(&hex("03 00000000"));

    let (kind, body) = reader.next_message().unwrap().unwrap();
    assert_eq!(kind, HELLO);
    let hello = Hello::parse(&body).unwrap();
    assert_eq!((hello.width, hello.height, hello.fps), (1920, 1080, 60));
    assert_eq!(hello.name, "pc");

    let (kind, body) = reader.next_message().unwrap().unwrap();
    assert_eq!(kind, PICTURE);
    assert_eq!(picture(&body), Some(vec![vec![0x09, 0xF0]]));

    assert_eq!(reader.next_message(), Ok(Some((0x03, vec![]))));
    assert_eq!(reader.next_message(), Ok(None));
}

#[test]
fn a_message_split_across_reads_waits_for_the_rest() {
    let mut reader = Reader::default();
    let bytes = hex("02 0b000000 01 04030201 0000000109f0");
    let (head, tail) = bytes.split_at(7);
    reader.push(head);
    assert_eq!(reader.next_message(), Ok(None));
    reader.push(tail);
    assert!(reader.next_message().unwrap().is_some());
}

#[test]
fn a_body_too_long_to_be_real_is_an_error() {
    let mut reader = Reader::default();
    reader.push(&hex("02 01004000 00"));
    assert_eq!(reader.next_message(), Err(TooLong));
}

#[test]
fn turns_away_what_is_not_a_sender_it_knows() {
    assert!(Hello::parse(&hex("594d4952 0100 8007")).is_err());
    assert!(Hello::parse(&hex("47455420 0100 8007 3804 3c00")).is_err());
    let newer = Hello::parse(&hex("594d4952 0200 8007 3804 3c00"));
    assert!(newer.unwrap_err().contains("version 2"));
    // A name is optional
    assert_eq!(
        Hello::parse(&hex("594d4952 0100 8007 3804 3c00"))
            .unwrap()
            .name,
        ""
    );
}

#[test]
fn takes_a_picture_apart_at_start_codes_of_either_length() {
    let body = hex("01 00000000  00000001 6764  000001 68ee  00 00000001 6588 0000  000001");
    let nals = picture(&body).unwrap();
    assert_eq!(
        nals,
        vec![vec![0x67, 0x64], vec![0x68, 0xEE], vec![0x65, 0x88]]
    );
    assert_eq!(picture(&hex("00 00000000")), None);
    assert_eq!(picture(&hex("00 0000")), None);
}
