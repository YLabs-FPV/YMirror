//! The YMirror desktop sender, as a library: capture and encode a screen and
//! send it to ymirror on the Pi. The command line and, later, the Tauri app
//! are thin front ends on this. Nothing here prints; status is reported only
//! through the event channel a caller passes to [`run`].

pub mod backend;
pub mod link;
pub mod sender;

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::Sender;

use anyhow::Result;

use backend::Backend;
use backend::ffmpeg::{self, FfmpegBackend};
use backend::file::FileBackend;

pub use link::{Level, State};

/// For `--list`: the encoders this build knows and whether each opens here.
pub fn encoders() -> Vec<(&'static str, bool)> {
    ffmpeg::survey()
}

/// Which encoder to use. `Auto` probes the hardware ones and falls back to
/// x264.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Encoder {
    Auto,
    X264,
    Nvenc,
    Qsv,
    VideoToolbox,
}

/// How the encoder is allowed to vary the bitrate around `bitrate_bps`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum RateControl {
    #[default]
    Cbr,
    Vbr,
}

/// Everything a run needs. The front end fills this in from its arguments.
pub struct Settings {
    /// The Pi, as "host" or "host:port"; the port defaults to 9735
    pub pi: String,
    /// How this sender names itself to the Pi (may be empty)
    pub name: String,
    pub width: u16,
    pub height: u16,
    pub fps: u16,
    pub bitrate_bps: u32,
    pub rate_control: RateControl,
    pub encoder: Encoder,
    /// Which display to capture (ffmpeg's `ddagrab` output index)
    pub display: u32,
    /// A prepared FLV file to replay instead of capturing a screen
    pub play: Option<PathBuf>,
}

/// What the library tells its front end about a run.
#[derive(Debug)]
pub enum Event {
    Connecting {
        pi: String,
    },
    /// The Pi couldn't be reached; a retry follows
    Unreachable(String),
    Connected,
    /// The Pi answered our Hello
    Welcomed,
    /// The connection ended; a reconnect follows
    Disconnected,
    Status {
        state: State,
        shown: u32,
        skipped: u32,
    },
    NeedKeyframe,
    Notice {
        level: Level,
        text: String,
    },
    /// A picture was dropped to keep latency down
    Dropped,
    /// Something from the capture-and-encode side: which encoder, a probe result
    Backend(String),
    /// The backend has no more pictures; the run is over
    Ended,
}

/// Picks a backend from `settings` and runs until `stop` is set or the backend
/// ends. Blocks; the caller runs it on a thread if it wants to do anything else.
pub fn run(settings: Settings, events: Sender<Event>, stop: Arc<AtomicBool>) -> Result<()> {
    let backend: Box<dyn Backend> = match &settings.play {
        // A prepared file, for testing without a screen or an encoder
        Some(path) => Box::new(FileBackend::start(path, settings.fps)?),
        None => {
            let encoder = ffmpeg::choose(settings.encoder, &events)?;
            Box::new(FfmpegBackend::start(&settings, encoder, Arc::clone(&stop))?)
        }
    };
    sender::run(backend, &settings, &events, &stop)
}
