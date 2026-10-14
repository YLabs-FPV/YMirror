use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::Duration;

use super::flv::Item;
use super::source::Event;
use super::wire::{self, Hello, Level, Reader, State};

/// A sender that says nothing for this long is gone: it has pictures or,
/// failing those, an Alive message every second
const SILENCE: Duration = Duration::from_secs(5);
/// What we send is a few bytes. A sender that can't take them is stuck
const WRITE_TIMEOUT: Duration = Duration::from_secs(1);

#[derive(Default)]
struct Connection {
    stream: Option<TcpStream>,
    /// Which connection this is, so one that ended can tell whether it
    /// has been replaced meanwhile
    id: u64,
    /// The counts when it began: a sender is told of its own pictures
    base: Option<(u32, u32)>,
}

/// The sender app on the other end, when there is one. See
/// docs/LINK_PROTOCOL.md for what is said to it
#[derive(Default)]
pub struct Peer {
    connection: Mutex<Connection>,
}

impl Peer {
    fn connection(&self) -> MutexGuard<'_, Connection> {
        self.connection.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn send(&self, message: &[u8]) {
        let mut connection = self.connection();
        let Some(stream) = &mut connection.stream else {
            return;
        };
        if stream.write_all(message).is_err() {
            let _ = stream.shutdown(Shutdown::Both);
            connection.stream = None;
        }
    }

    pub fn need_keyframe(&self) {
        self.send(&wire::need_keyframe());
    }

    pub fn notice(&self, level: Level, text: &str) {
        self.send(&wire::notice(level, text));
    }

    /// `shown` and `skipped` as counted since ymirror started
    pub fn status(&self, state: State, shown: u32, skipped: u32) {
        let (shown_before, skipped_before) =
            *self.connection().base.get_or_insert((shown, skipped));
        let shown = shown.wrapping_sub(shown_before);
        let skipped = skipped.wrapping_sub(skipped_before);
        self.send(&wire::status(state, shown, skipped));
    }

    /// A new sender takes the place of the one before it
    fn replace(&self, stream: TcpStream) -> u64 {
        let mut connection = self.connection();
        if let Some(old) = connection.stream.take() {
            let _ = old.shutdown(Shutdown::Both);
        }
        connection.stream = Some(stream);
        connection.id += 1;
        connection.base = None;
        connection.id
    }

    /// Closes the connection if it is still the current one
    fn close(&self, id: u64) -> bool {
        let mut connection = self.connection();
        if connection.id != id {
            return false;
        }
        if let Some(stream) = connection.stream.take() {
            let _ = stream.shutdown(Shutdown::Both);
        }
        true
    }
}

/// Waits for sender apps on `address`, on threads of its own. Their
/// pictures arrive as events, next to those of the other source
pub fn listen(address: &str, events: Sender<Event>) -> io::Result<Arc<Peer>> {
    let listener = TcpListener::bind(address)?;
    let peer = Arc::new(Peer::default());
    let accepting = Arc::clone(&peer);
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let (peer, events) = (Arc::clone(&accepting), events.clone());
            thread::spawn(move || match serve(stream, &peer, &events) {
                Ok(()) => println!("[sender] disconnected"),
                Err(e) => println!("[sender] gone: {e}"),
            });
        }
    });
    Ok(peer)
}

fn serve(mut stream: TcpStream, peer: &Peer, events: &Sender<Event>) -> io::Result<()> {
    stream.set_nodelay(true)?;
    stream.set_read_timeout(Some(SILENCE))?;
    stream.set_write_timeout(Some(WRITE_TIMEOUT))?;
    let id = peer.replace(stream.try_clone()?);
    let (greeted, result) = read(&mut stream, peer, events);
    // Only the current connection's ending should stop the goggles being
    // pinged — a connection already superseded by a newer one isn't why
    // they'd go quiet
    if peer.close(id) && greeted {
        let _ = events.send(Event::SenderGone);
    }
    result
}

/// Reads until the connection ends, returning whether it ever said Hello —
/// `serve` uses that to decide whether its ending is worth telling the
/// relay about.
fn read(stream: &mut TcpStream, peer: &Peer, events: &Sender<Event>) -> (bool, io::Result<()>) {
    let refuse = |reason: &str| {
        peer.notice(Level::Fatal, reason);
        Err(io::Error::other(reason.to_string()))
    };
    let mut reader = Reader::default();
    let mut greeted = false;
    let mut chunk = vec![0u8; 1 << 16];
    loop {
        let n = match stream.read(&mut chunk) {
            Ok(n) => n,
            Err(e) => return (greeted, Err(e)),
        };
        if n == 0 {
            return (greeted, Ok(()));
        }
        reader.push(&chunk[..n]);
        loop {
            let (kind, body) = match reader.next_message() {
                Ok(Some(message)) => message,
                Ok(None) => break,
                Err(wire::TooLong) => return (greeted, refuse("a message too long to be real")),
            };
            match kind {
                wire::HELLO => match Hello::parse(&body) {
                    Ok(hello) => {
                        println!(
                            "[sender] {} connected: {}x{} at {} fps",
                            hello.name, hello.width, hello.height, hello.fps
                        );
                        peer.send(&wire::welcome());
                        greeted = true;
                        // What was queued belongs to another stream
                        let _ = events.send(Event::Reset);
                    }
                    Err(reason) => return (greeted, refuse(&reason)),
                },
                _ if !greeted => return (greeted, refuse("not a ymirror sender")),
                wire::PICTURE => {
                    if let Some(frame) = wire::picture(&body) {
                        let _ = events.send(Event::Items(vec![Item::Frame(frame)]));
                    }
                }
                // Alive, which the read's timeout has already noted, or
                // something from a later version
                _ => {}
            }
        }
    }
}
