//! A live connection to ymirror: connects, sends Hello, and reads the Pi's
//! replies on a thread of its own. The sender writes pictures through it; the
//! reader thread turns what comes back into events and raises two flags the
//! sender watches — one asking for a keyframe, one saying the link is gone.

use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::thread;
use std::time::Duration;

use anyhow::{Context, Result};

use super::wire::{self, Reader};
use crate::Event;

pub const PORT: u16 = 9735;

const WRITE_TIMEOUT: Duration = Duration::from_millis(150);

pub struct Link {
    stream: TcpStream,
    want_keyframe: Arc<AtomicBool>,
    dead: Arc<AtomicBool>,
}

impl Link {
    /// Connects to `pi` ("host" or "host:port"), announces the stream with
    /// Hello, and starts reading replies. Fails if the Pi can't be reached.
    pub fn connect(
        pi: &str,
        width: u16,
        height: u16,
        fps: u16,
        name: &str,
        events: Sender<Event>,
    ) -> Result<Self> {
        let stream =
            TcpStream::connect(with_port(pi)).with_context(|| format!("couldn't reach {pi}"))?;
        stream.set_nodelay(true)?;

        let mut writer = stream.try_clone()?;
        writer.write_all(&wire::hello(width, height, fps, name))?;
        writer.set_write_timeout(Some(WRITE_TIMEOUT))?;

        let want_keyframe = Arc::new(AtomicBool::new(false));
        let dead = Arc::new(AtomicBool::new(false));
        let reading = stream.try_clone()?;
        thread::spawn({
            let (want_keyframe, dead) = (Arc::clone(&want_keyframe), Arc::clone(&dead));
            move || {
                read(reading, &events, &want_keyframe);
                dead.store(true, Ordering::SeqCst);
            }
        });

        Ok(Self {
            stream: writer,
            want_keyframe,
            dead,
        })
    }

    /// Blocks for at most [`WRITE_TIMEOUT`] — see [`is_stall`] for telling a
    /// socket that just needs a moment apart from one that's actually gone.
    pub fn send_picture(&mut self, keyframe: bool, timestamp: u32, data: &[u8]) -> io::Result<()> {
        self.stream
            .write_all(&wire::picture(keyframe, timestamp, data))
    }

    pub fn send_alive(&mut self) -> io::Result<()> {
        self.stream.write_all(&wire::alive())
    }

    /// Whether the Pi has asked for a keyframe since this was last called.
    pub fn take_keyframe_request(&self) -> bool {
        self.want_keyframe.swap(false, Ordering::SeqCst)
    }

    /// True once the reader thread has seen the connection end.
    pub fn is_dead(&self) -> bool {
        self.dead.load(Ordering::SeqCst)
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        let _ = self.stream.shutdown(Shutdown::Both);
    }
}

/// Whether `e` is [`send_picture`](Link::send_picture) giving up on a write
/// that just didn't fit in [`WRITE_TIMEOUT`]
pub fn is_stall(e: &io::Error) -> bool {
    matches!(
        e.kind(),
        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
    )
}

fn with_port(pi: &str) -> String {
    if pi.contains(':') {
        pi.to_string()
    } else {
        format!("{pi}:{PORT}")
    }
}

/// Reads the Pi until the connection ends. Status and Notices become events;
/// NeedKeyframe raises the flag the sender watches.
fn read(mut stream: TcpStream, events: &Sender<Event>, want_keyframe: &AtomicBool) {
    let mut reader = Reader::default();
    let mut chunk = vec![0u8; 1 << 16];
    loop {
        let n = match stream.read(&mut chunk) {
            Ok(0) => return,
            Ok(n) => n,
            Err(_) => return,
        };
        reader.push(&chunk[..n]);
        loop {
            let (kind, body) = match reader.next_message() {
                Ok(Some(message)) => message,
                Ok(None) => break,
                // A body too long to be real: treat the link as spent
                Err(wire::TooLong) => return,
            };
            match kind {
                wire::WELCOME => {
                    let _ = events.send(Event::Welcomed);
                }
                wire::STATUS => {
                    if let Some((state, shown, skipped)) = wire::status_parts(&body) {
                        let _ = events.send(Event::Status {
                            state,
                            shown,
                            skipped,
                        });
                    }
                }
                wire::NEED_KEYFRAME => {
                    want_keyframe.store(true, Ordering::SeqCst);
                    let _ = events.send(Event::NeedKeyframe);
                }
                wire::NOTICE => {
                    let (level, text) = wire::notice_parts(&body);
                    let _ = events.send(Event::Notice { level, text });
                }
                // A type a later version adds: skipped by its length already
                _ => {}
            }
        }
    }
}

#[cfg(test)]
#[path = "connection.test.rs"]
mod tests;
