//! Video straight to the goggles, over the PC interface DJI Assistant uses

pub mod duml;
mod handshake;
pub mod usb;
mod video;

use std::io;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::{Event, Level, State};
use handshake::{Change, Handshake, Phase};
use usb::Transport;
use video::Packetizer;

/// 49 KB pictures show, ~65 KB ones freeze the goggles until a power cycle
pub const MAX_PICTURE: usize = 56_000;
pub const MAX_AVERAGE_PICTURE: u32 = 50_000;

const READ_WAIT: Duration = Duration::from_millis(20);
const STATUS_EVERY: Duration = Duration::from_secs(1);
/// A keyframe right after simulator mode starts isn't shown
const SETTLE: Duration = Duration::from_secs(1);
/// Nor is the first keyframe after that: the second one, half a second
/// later, starts the picture
const SECOND_KEYFRAME_AFTER: u32 = 30;

struct Control {
    handshake: Handshake,
    packetizer: Packetizer,
}

pub struct Goggles {
    transport: Arc<dyn Transport>,
    control: Arc<Mutex<Control>>,
    /// So video and control never interleave
    writing: Arc<Mutex<()>>,
    dead: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    shown: Arc<AtomicU32>,
    keyframes: u8,
    since_keyframe: u32,
    ready_since: Option<Instant>,
}

impl Goggles {
    pub fn open(events: Sender<Event>) -> Result<Self, usb::OpenError> {
        let transport: Arc<dyn Transport> = Arc::from(usb::open()?);
        let goggles = Self {
            transport,
            control: Arc::new(Mutex::new(Control {
                handshake: Handshake::new(Instant::now()),
                packetizer: Packetizer::default(),
            })),
            writing: Arc::new(Mutex::new(())),
            dead: Arc::new(AtomicBool::new(false)),
            stop: Arc::new(AtomicBool::new(false)),
            shown: Arc::new(AtomicU32::new(0)),
            keyframes: 0,
            since_keyframe: 0,
            ready_since: None,
        };
        let reader = Reader {
            transport: Arc::clone(&goggles.transport),
            control: Arc::clone(&goggles.control),
            writing: Arc::clone(&goggles.writing),
            stop: Arc::clone(&goggles.stop),
            shown: Arc::clone(&goggles.shown),
            events,
        };
        let dead = Arc::clone(&goggles.dead);
        thread::spawn(move || {
            reader.run();
            dead.store(true, Ordering::SeqCst);
        });
        Ok(goggles)
    }

    /// Until the goggles are in simulator mode, pictures are dropped
    pub fn send_picture(&mut self, keyframe: bool, data: &[u8]) -> io::Result<()> {
        if self.is_dead() {
            return Err(io::ErrorKind::NotConnected.into());
        }
        let mut control = self.control.lock().unwrap();
        if control.handshake.phase() != Phase::Ready {
            self.keyframes = 0;
            self.ready_since = None;
            return Ok(());
        }
        if self.ready_since.get_or_insert_with(Instant::now).elapsed() < SETTLE {
            return Ok(());
        }
        if self.keyframes == 0 && !keyframe {
            return Ok(());
        }
        if keyframe {
            self.keyframes = self.keyframes.saturating_add(1);
            self.since_keyframe = 0;
        } else {
            self.since_keyframe += 1;
        }

        let picture = video::essentials(data);
        let mut wire = Vec::with_capacity(picture.len() + picture.len() / 64 + 64);
        let Control {
            handshake,
            packetizer,
        } = &mut *control;
        packetizer.packetize(&picture, unix_ms(), || handshake.next_sequence(), &mut wire);
        drop(control);

        let _writing = self.writing.lock().unwrap();
        self.transport.write(&wire)?;
        self.shown.fetch_add(1, Ordering::Relaxed);
        Ok(())
    }

    pub fn wants_keyframe(&self) -> bool {
        let settled = self.ready_since.is_some_and(|at| at.elapsed() >= SETTLE);
        settled
            && (self.keyframes == 0
                || self.keyframes == 1 && self.since_keyframe >= SECOND_KEYFRAME_AFTER)
    }

    pub fn is_dead(&self) -> bool {
        self.dead.load(Ordering::SeqCst)
    }
}

impl Drop for Goggles {
    fn drop(&mut self) {
        // Without heartbeats the goggles leave simulator mode
        self.stop.store(true, Ordering::SeqCst);
    }
}

struct Reader {
    transport: Arc<dyn Transport>,
    control: Arc<Mutex<Control>>,
    writing: Arc<Mutex<()>>,
    stop: Arc<AtomicBool>,
    shown: Arc<AtomicU32>,
    events: Sender<Event>,
}

impl Reader {
    fn run(&self) {
        let mut reassembler = duml::Reassembler::default();
        let mut next_status = Instant::now();
        while !self.stop.load(Ordering::SeqCst) {
            let data = match self.transport.read(READ_WAIT) {
                Ok(data) => data,
                Err(e) => return self.notice(Level::Warning, format!("lost the goggles: {e}")),
            };
            let now = Instant::now();
            let mut control = self.control.lock().unwrap();
            for packet in reassembler.push(&data) {
                if let Some(change) = control.handshake.receive(&packet, now) {
                    self.report(change);
                }
            }
            let due = match control.handshake.poll(now) {
                Ok(due) => due,
                Err(handshake::Lost(why)) => return self.notice(Level::Warning, why.into()),
            };
            let phase = control.handshake.phase();
            drop(control);

            if !due.is_empty() {
                let mut wire = Vec::new();
                for packet in &due {
                    packet.write_to(&mut wire);
                }
                let _writing = self.writing.lock().unwrap();
                if let Err(e) = self.transport.write(&wire) {
                    return self.notice(Level::Warning, format!("lost the goggles: {e}"));
                }
            }
            if now >= next_status {
                self.status(phase);
                next_status = now + STATUS_EVERY;
            }
        }
    }

    fn report(&self, change: Change) {
        match change {
            Change::Identified(identity) => {
                let _ = self.events.send(Event::Identified);
                let (level, text) = match model(&identity) {
                    Some(model) => (Level::Info, format!("{model} ({identity})")),
                    None => (
                        Level::Warning,
                        format!("{identity}: not goggles this is known to work with"),
                    ),
                };
                self.notice(level, text);
            }
            Change::Ready => {
                self.status(Phase::Ready);
                self.notice(Level::Info, "the goggles are in simulator mode".into());
            }
            Change::SimulatorRefused(code) => self.notice(
                Level::Warning,
                format!(
                    "the goggles refused simulator mode (status {code:02x}); \
                     open More → DJI Virtual Flight on them"
                ),
            ),
        }
    }

    fn status(&self, phase: Phase) {
        let state = match phase {
            Phase::Ready => State::Showing,
            Phase::Connecting | Phase::Identified => State::Waiting,
        };
        let _ = self.events.send(Event::Status {
            state,
            shown: self.shown.load(Ordering::Relaxed),
        });
    }

    fn notice(&self, level: Level, text: String) {
        let _ = self.events.send(Event::Notice { level, text });
    }
}

fn model(identity: &str) -> Option<&'static str> {
    if identity.starts_with("E3T ZV900") {
        Some("DJI Goggles 2")
    } else if identity.starts_with("E3T ZV901") {
        Some("DJI Goggles Integra")
    } else {
        None
    }
}

fn unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}
