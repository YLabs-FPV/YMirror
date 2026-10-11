use super::*;

fn hex(text: &str) -> Vec<u8> {
    let digits: Vec<u8> = text.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    digits
        .chunks(2)
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
        .collect()
}

// The vectors of docs/LINK_PROTOCOL.md, section 4, written and read back.

#[test]
fn writes_the_senders_messages_as_the_protocol_has_them() {
    assert_eq!(
        hello(1920, 1080, 60, "pc"),
        hex("01 0e000000 594d4952 0100 8007 3804 3c00 7063")
    );
    assert_eq!(
        picture(true, 0x0102_0304, &hex("00 00 00 01 09 f0")),
        hex("02 0b000000 01 04030201 0000000109f0")
    );
    assert_eq!(alive(), hex("03 00000000"));
}

#[test]
fn writes_the_pis_messages_as_the_protocol_has_them() {
    assert_eq!(welcome(), hex("81 02000000 0100"));
    assert_eq!(
        status(State::Showing, 1000, 3),
        hex("82 09000000 02 e8030000 03000000")
    );
    assert_eq!(need_keyframe(), hex("83 00000000"));
    assert_eq!(notice(Level::Fatal, "no"), hex("84 03000000 02 6e6f"));
}

#[test]
fn reads_the_pis_messages() {
    let mut reader = Reader::default();
    reader.push(&welcome());
    reader.push(&status(State::Showing, 1000, 3));
    reader.push(&need_keyframe());
    reader.push(&notice(Level::Fatal, "no"));

    let (kind, body) = reader.next_message().unwrap().unwrap();
    assert_eq!(kind, WELCOME);
    assert_eq!(welcome_version(&body), Some(1));

    let (kind, body) = reader.next_message().unwrap().unwrap();
    assert_eq!(kind, STATUS);
    assert_eq!(status_parts(&body), Some((State::Showing, 1000, 3)));

    assert_eq!(reader.next_message().unwrap().unwrap().0, NEED_KEYFRAME);

    let (kind, body) = reader.next_message().unwrap().unwrap();
    assert_eq!(kind, NOTICE);
    assert_eq!(notice_parts(&body), (Level::Fatal, "no".into()));

    assert_eq!(reader.next_message(), Ok(None));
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
    assert_eq!(
        picture_parts(&body),
        Some((true, 0x0102_0304, &hex("00 00 00 01 09 f0")[..]))
    );

    assert_eq!(reader.next_message(), Ok(Some((ALIVE, vec![]))));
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
fn a_notice_without_text_still_reads() {
    assert_eq!(notice_parts(&[]), (Level::Info, String::new()));
    assert_eq!(notice_parts(&[1]), (Level::Warning, String::new()));
}
