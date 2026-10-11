use super::*;

#[test]
fn enters_when_a_start_is_accepted() {
    let mut presence = Presence::default();
    assert_eq!(presence.watch(0, 0), None);
    assert!(!presence.showing());
    assert_eq!(presence.watch(1, 0), Some(Change::Entered));
    assert!(presence.showing());
    assert_eq!(presence.watch(1, 0), None);
}

#[test]
fn leaves_once_the_pings_go_unanswered() {
    let mut presence = Presence::default();
    presence.watch(1, 0);
    for answered in 1..=20 {
        presence.pinged();
        assert_eq!(presence.watch(1, answered), None);
    }
    for _ in 0..LOST_AFTER - 1 {
        presence.pinged();
        assert_eq!(presence.watch(1, 20), None);
    }
    presence.pinged();
    assert_eq!(presence.watch(1, 20), Some(Change::Left));
    assert!(!presence.showing());
}

#[test]
fn comes_back_only_on_a_start_accepted_after_leaving() {
    let mut presence = Presence::default();
    presence.watch(1, 0);
    for _ in 0..LOST_AFTER {
        presence.pinged();
    }
    assert_eq!(presence.watch(1, 0), Some(Change::Left));
    assert_eq!(presence.watch(1, 0), None);
    // Answered pings alone aren't enough
    assert_eq!(presence.watch(1, 5), None);
    assert_eq!(presence.watch(2, 5), Some(Change::Entered));
}

#[test]
fn a_link_with_nobody_on_it_always_shows() {
    let mut presence = Presence::assumed();
    for _ in 0..100 {
        presence.pinged();
        assert_eq!(presence.watch(0, 0), None);
    }
    assert!(presence.showing());
}

#[test]
fn answers_from_before_it_began_do_not_count() {
    let mut presence = Presence::since(3, 40);
    assert_eq!(presence.watch(3, 40), None);
    assert_eq!(presence.watch(4, 41), Some(Change::Entered));
}
