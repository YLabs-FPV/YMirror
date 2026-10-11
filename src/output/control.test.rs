use super::*;

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

#[test]
fn starts_a_session_byte_for_byte_like_the_reference() {
    let mut control = Control::new();
    let start: Vec<String> = control.start().iter().map(|f| hex(f)).collect();
    assert_eq!(
        start,
        [
            "55cc49571300000055130403021c00024000000000200000003372",
            "55cc49570e000000550e0466023c01024000ff00efc6",
            "55cc495716000000551604fc02bc020240004f0400000000ffffffff2b35",
            "55cc49571100000055110492021c0302400b1a010100002e07",
        ]
    );
    assert_eq!(
        hex(&control.due(ms(500))[0]),
        "55cc49571300000055130403021c0402400000000020000000662c"
    );
}

#[test]
fn pings_every_half_second() {
    let mut control = Control::new();
    assert!(control.due(ms(499)).is_empty());
    assert_eq!(control.due(ms(500)).len(), 1);
    assert!(control.due(ms(900)).is_empty());
    assert_eq!(control.due(ms(1600)).len(), 2);
    assert_eq!(control.next_ping(), ms(2000));
}

#[test]
fn a_long_stall_is_not_made_up_for_in_a_burst() {
    let mut control = Control::new();
    assert_eq!(control.due(ms(60_000)).len(), 1);
    assert_eq!(control.next_ping(), ms(60_500));
}
