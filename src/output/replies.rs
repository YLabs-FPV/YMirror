use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::thread;
use std::time::Instant;

use super::duml::{Frame, Unwrapper};

const CMD_SET_GENERAL: u8 = 0x00;
const CMD_PING: u8 = 0x00;
const CMD_VERSION: u8 = 0xFF;
const CMD_SET_VIDEO: u8 = 0x0B;
const CMD_START: u8 = 0x1A;
/// What an accepted start command is answered with
const ACCEPTED: [u8; 1] = [0x00];

/// The first two are counted since they were last taken, the rest since
/// the beginning
#[derive(Default)]
pub struct Counters {
    ping_acks: AtomicU32,
    frames: AtomicU32,
    pings_answered: AtomicU32,
    starts_accepted: AtomicU32,
    heard: AtomicBool,
}

impl Counters {
    /// Ping acknowledgements and frames of any kind, starting both over
    pub fn take(&self) -> (u32, u32) {
        (
            self.ping_acks.swap(0, Ordering::Relaxed),
            self.frames.swap(0, Ordering::Relaxed),
        )
    }

    /// Whether the goggles have said anything at all
    pub fn heard(&self) -> bool {
        self.heard.load(Ordering::Relaxed)
    }

    pub fn pings_answered(&self) -> u32 {
        self.pings_answered.load(Ordering::Relaxed)
    }

    pub fn starts_accepted(&self) -> u32 {
        self.starts_accepted.load(Ordering::Relaxed)
    }
}

/// Every frame that says something new, for working out what the goggles
/// report about themselves
struct Trace {
    since: Instant,
    /// The last payload of each kind of frame, by sender, type and command
    last: HashMap<(u8, u8, u8, u8), Vec<u8>>,
}

impl Trace {
    fn new() -> Self {
        Self {
            since: Instant::now(),
            last: HashMap::new(),
        }
    }

    /// Whether `f` differs from the last frame of its kind
    fn changed(&mut self, f: &Frame) -> bool {
        let key = (f.src, f.flags, f.cmd_set, f.cmd_id);
        if self.last.get(&key).is_some_and(|last| last == f.payload) {
            return false;
        }
        self.last.insert(key, f.payload.to_vec());
        true
    }

    fn on_frame(&mut self, f: &Frame) {
        if !self.changed(f) {
            return;
        }
        println!(
            "[trace] {:8.3}s from 0x{:02x} type {:02x} seq {:04x} {:02x}/{:02x}: {}",
            self.since.elapsed().as_secs_f64(),
            f.src,
            f.flags,
            f.seq,
            f.cmd_set,
            f.cmd_id,
            hex(f.payload)
        );
    }
}

/// What the goggles send back. Nothing in it needs answering, but it has to
/// be read or their side of the pipe fills up, and the ping
/// acknowledgements show the link is alive
pub struct Replies {
    unwrapper: Unwrapper,
    counters: Arc<Counters>,
    /// Acknowledgements already logged, by sender and command
    seen: Vec<(u8, u8, u8)>,
    trace: Option<Trace>,
}

impl Replies {
    pub fn new(counters: Arc<Counters>) -> Self {
        Self {
            unwrapper: Unwrapper::default(),
            counters,
            seen: Vec::new(),
            trace: None,
        }
    }

    /// Logs every frame that differs from the last of its kind, in place
    /// of the first acknowledgement of each command
    pub fn traced(mut self) -> Self {
        self.trace = Some(Trace::new());
        self
    }

    /// Reads the goggles on a thread of its own until the port closes
    pub fn spawn(mut port: File, counters: Arc<Counters>, trace: bool) {
        thread::spawn(move || {
            let mut replies = Self::new(counters);
            if trace {
                replies = replies.traced();
            }
            let mut chunk = [0u8; 65536];
            while let Ok(n) = port.read(&mut chunk) {
                if n == 0 {
                    break;
                }
                replies.push(&chunk[..n]);
            }
        });
    }

    pub fn push(&mut self, data: &[u8]) {
        self.unwrapper.push(data);
        while let Some(payload) = self.unwrapper.next_payload() {
            if let Some(frame) = Frame::parse(&payload) {
                self.on_frame(&frame);
            }
        }
    }

    fn on_frame(&mut self, f: &Frame) {
        self.counters.frames.fetch_add(1, Ordering::Relaxed);
        self.counters.heard.store(true, Ordering::Relaxed);
        if let Some(trace) = &mut self.trace {
            trace.on_frame(f);
        }
        // The rest is the goggles' own status traffic
        if !f.is_response() {
            return;
        }
        if (f.cmd_set, f.cmd_id) == (CMD_SET_GENERAL, CMD_PING) {
            self.counters.ping_acks.fetch_add(1, Ordering::Relaxed);
            self.counters.pings_answered.fetch_add(1, Ordering::Relaxed);
        }
        if (f.cmd_set, f.cmd_id) == (CMD_SET_VIDEO, CMD_START) && f.payload == ACCEPTED {
            self.counters
                .starts_accepted
                .fetch_add(1, Ordering::Relaxed);
        }
        let key = (f.src, f.cmd_set, f.cmd_id);
        if self.trace.is_some() || self.seen.contains(&key) {
            return;
        }
        self.seen.push(key);
        println!("[goggles] {}", describe(f));
    }
}

fn describe(f: &Frame) -> String {
    if (f.cmd_set, f.cmd_id) == (CMD_SET_GENERAL, CMD_VERSION) {
        // A status byte, then the text up to its terminator
        let text = f.payload.get(1..).unwrap_or_default();
        let text = text.split(|&b| b == 0).next().unwrap_or_default();
        return format!("firmware {}", String::from_utf8_lossy(text));
    }
    format!(
        "0x{:02x} answered {:02x}/{:02x} with {}",
        f.src,
        f.cmd_set,
        f.cmd_id,
        hex(f.payload)
    )
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
#[path = "replies.test.rs"]
mod tests;
