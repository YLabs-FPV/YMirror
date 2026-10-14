use std::fs;

use super::*;

/// A session on a dry-run "port" (a regular file stands in for the serial
/// port — see `Link::open`), so `stop` can be checked without real goggles.
fn dry_run(path: &std::path::Path) -> Session {
    let link = Link::open(path.to_str().unwrap()).unwrap();
    Session::new(link, Arc::new(Counters::default()))
}

#[test]
fn stop_undoes_start_and_keep_alive_sends_nothing_after() {
    let path = std::env::temp_dir().join("ymirror-session-stop-test.bin");
    let mut session = dry_run(&path);

    session.start().unwrap();
    assert!(session.is_started());

    session.stop();
    assert!(!session.is_started());

    // keep_alive is a no-op once stopped — GOGGLES_PROTOCOL.md has no stop
    // command, only "stop pinging", so this is the whole mechanism
    let before = fs::metadata(&path).unwrap().len();
    session.keep_alive().unwrap();
    let after = fs::metadata(&path).unwrap().len();
    assert_eq!(before, after, "keep_alive after stop should send nothing");

    fs::remove_file(&path).ok();
}

#[test]
fn stop_is_fine_to_call_without_ever_having_started() {
    let path = std::env::temp_dir().join("ymirror-session-stop-idle-test.bin");
    let mut session = dry_run(&path);

    session.stop();
    assert!(!session.is_started());

    fs::remove_file(&path).ok();
}
