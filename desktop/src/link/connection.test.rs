use std::io::Read;
use std::net::TcpListener;
use std::sync::mpsc;
use std::time::Duration;

use super::*;

#[test]
fn dropping_the_link_closes_the_connection_at_once() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();

    let (tx, _rx) = mpsc::channel();
    let link = Link::connect(&addr.to_string(), 1920, 1080, 60, "test", tx).unwrap();

    let (mut server, _) = listener.accept().unwrap();
    server
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    // Drain the Hello the connect sent, so it isn't mistaken for the EOF
    let mut buf = [0u8; 256];
    let greeting = server.read(&mut buf).unwrap();
    assert!(greeting > 0, "expected the Hello before anything else");

    drop(link);

    let n = server.read(&mut buf).unwrap();
    assert_eq!(n, 0, "expected EOF right after the Link was dropped");
}

#[test]
fn is_stall_only_matches_a_write_timing_out() {
    assert!(is_stall(&io::Error::from(io::ErrorKind::TimedOut)));
    assert!(is_stall(&io::Error::from(io::ErrorKind::WouldBlock)));
    assert!(!is_stall(&io::Error::from(io::ErrorKind::BrokenPipe)));
    assert!(!is_stall(&io::Error::from(io::ErrorKind::ConnectionReset)));
    assert!(!is_stall(&io::Error::other("something else")));
}

/// A receiver that never reads eventually makes `send_picture` time out
/// rather than block forever — and that's reported as a stall, not a
/// broken connection, so the caller knows to drop and keep going.
#[test]
fn a_receiver_that_never_reads_times_out_a_send_as_a_stall() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();

    let (tx, _rx) = mpsc::channel();
    let mut link = Link::connect(&addr.to_string(), 1920, 1080, 60, "test", tx).unwrap();

    // Accepted, but never read from again: its receive buffer fills and
    // stays full, so our sends eventually can't complete
    let (server, _) = listener.accept().unwrap();

    let big_picture = vec![0u8; 8 << 20];
    let result = (0..64)
        .map(|i| link.send_picture(i == 0, i, &big_picture))
        .find(|r| r.is_err());

    drop(server);
    let error = result
        .expect("expected a send to eventually fail")
        .unwrap_err();
    assert!(is_stall(&error), "expected a timeout, got {error:?}");
}
