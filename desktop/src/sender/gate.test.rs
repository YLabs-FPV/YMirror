use super::*;

#[test]
fn the_first_picture_must_be_a_keyframe() {
    let gate = Gate::new();
    assert!(!gate.may_send(false));
    assert!(gate.may_send(true));
}

#[test]
fn once_a_keyframe_is_sent_the_rest_flow() {
    let mut gate = Gate::new();
    gate.sent(true);
    assert!(gate.may_send(false));
    assert!(gate.may_send(true));
}

#[test]
fn after_a_drop_only_a_keyframe_passes() {
    let mut gate = Gate::new();
    gate.sent(true);
    assert!(gate.may_send(false));

    gate.dropped();
    assert!(!gate.may_send(false));
    assert!(gate.may_send(true));

    gate.sent(true);
    assert!(gate.may_send(false));
}

#[test]
fn reset_waits_for_a_keyframe_again() {
    let mut gate = Gate::new();
    gate.sent(true);
    gate.reset();
    assert!(!gate.may_send(false));
    assert!(gate.may_send(true));
}

#[test]
fn a_non_keyframe_reaching_the_socket_does_not_clear_the_wait() {
    // Only a keyframe lifts the wait; sent() for a P-frame is reported but
    // can't happen while awaiting, and must not flip the flag if it did.
    let mut gate = Gate::new();
    gate.sent(false);
    assert!(!gate.may_send(false));
}
