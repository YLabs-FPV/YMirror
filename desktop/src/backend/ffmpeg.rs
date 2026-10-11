//! Capture and encode by driving ffmpeg as a child process. It captures the
//! screen, encodes H.264 with the chosen encoder, and writes FLV to its
//! stdout; we read that back into whole pictures. This gets every platform and
//! encoder working with little code; the native, lower-latency backends come
//! later.
//!
//! ffmpeg can't be asked for a keyframe or a new bitrate while running, so
//! `request_keyframe` and `set_bitrate` return false and the stream leans on a
//! one-second keyframe interval, as `docs/LINK_PROTOCOL.md` allows.

use std::io::Read;
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};

use super::flv::{Item, Reader};
use super::{Assembler, Backend, Picture};
use crate::{Encoder, Event, Settings};

/// x264's own options, since its `zerolatency` tune and `veryfast` preset don't
/// set all of what the goggles need. The exact line the Pi's checker accepts.
const X264_PARAMS: &str = "bframes=0:ref=1:slices=1:sliced-threads=0:weightp=0:psy=0:\
chroma-qp-offset=0:aud=0:repeat-headers=1:scenecut=0:deblock=0,0:cabac=1:8x8dct=1";

/// How often `next_picture` wakes to notice a stop while waiting on ffmpeg.
const WAIT: Duration = Duration::from_millis(250);

pub struct FfmpegBackend {
    child: Child,
    pictures: Receiver<Result<Picture>>,
    stop: Arc<AtomicBool>,
}

impl FfmpegBackend {
    /// Starts ffmpeg capturing `settings.display` with `encoder` (which must be
    /// a concrete encoder, not `Auto` — resolve that with [`choose`] first).
    pub fn start(settings: &Settings, encoder: Encoder, stop: Arc<AtomicBool>) -> Result<Self> {
        let mut child = capture_command(settings, encoder)?
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            // Let ffmpeg's own warnings and errors reach the terminal; they are
            // how a capture or encoder problem explains itself
            .stderr(Stdio::inherit())
            .spawn()
            .context("couldn't start ffmpeg (is it on the PATH?)")?;

        let stdout = child.stdout.take().context("ffmpeg has no output")?;
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || read(stdout, &tx));

        Ok(Self {
            child,
            pictures: rx,
            stop,
        })
    }
}

impl Backend for FfmpegBackend {
    fn next_picture(&mut self) -> Result<Picture> {
        loop {
            if self.stop.load(Ordering::SeqCst) {
                bail!("stopped");
            }
            match self.pictures.recv_timeout(WAIT) {
                Ok(picture) => return picture,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => bail!("ffmpeg ended"),
            }
        }
    }

    fn request_keyframe(&mut self) -> bool {
        false
    }

    fn set_bitrate(&mut self, _bits_per_second: u32) -> bool {
        false
    }
}

impl Drop for FfmpegBackend {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Reads ffmpeg's FLV output into whole pictures until the stream ends.
fn read(mut stdout: ChildStdout, tx: &mpsc::Sender<Result<Picture>>) {
    let mut flv = Reader::new();
    let mut assembler = Assembler::new();
    let started = Instant::now();
    let mut chunk = vec![0u8; 1 << 20];
    loop {
        let n = match stdout.read(&mut chunk) {
            Ok(0) | Err(_) => return,
            Ok(n) => n,
        };
        let items = match flv.push(&chunk[..n]) {
            Ok(items) => items,
            Err(e) => {
                let _ = tx.send(Err(e));
                return;
            }
        };
        for item in items {
            match item {
                Item::Config { sps, pps } => assembler.config(sps, pps),
                Item::Frame(nals) => {
                    if let Some((keyframe, data)) = assembler.assemble(&nals) {
                        let picture = Picture {
                            data,
                            keyframe,
                            timestamp: started.elapsed().as_millis() as u32,
                        };
                        if tx.send(Ok(picture)).is_err() {
                            return;
                        }
                    }
                }
            }
        }
    }
}

/// Resolves `Auto` by really opening each candidate encoder and keeping the
/// first that works, ending at x264, which always does. A named encoder is
/// returned as-is; if it can't open, the capture fails later with ffmpeg's own
/// reason. Reports what it chose through `events`.
pub fn choose(encoder: Encoder, events: &mpsc::Sender<Event>) -> Result<Encoder> {
    if encoder != Encoder::Auto {
        return Ok(encoder);
    }
    for &candidate in auto_candidates() {
        let _ = events.send(Event::Backend(format!("probing {}", name(candidate))));
        if opens(candidate) {
            let _ = events.send(Event::Backend(format!("using {}", name(candidate))));
            return Ok(candidate);
        }
        let _ = events.send(Event::Backend(format!(
            "{} didn't open, trying the next",
            name(candidate)
        )));
    }
    bail!("no encoder opened, not even x264")
}

/// The order `auto` tries. Quick Sync is left out here: this development PC has
/// no working Intel graphics, and the brief says to skip it. Ask for it with
/// `--encoder qsv` on a machine that has it.
fn auto_candidates() -> &'static [Encoder] {
    if cfg!(target_os = "windows") {
        &[Encoder::Nvenc, Encoder::X264]
    } else if cfg!(target_os = "macos") {
        &[Encoder::VideoToolbox, Encoder::X264]
    } else {
        &[Encoder::X264]
    }
}

/// For `--list`: each encoder this build knows, its display name, and whether
/// it actually opens on this machine right now.
pub fn survey() -> Vec<(&'static str, bool)> {
    let encoders = if cfg!(target_os = "macos") {
        &[Encoder::X264, Encoder::Nvenc, Encoder::VideoToolbox][..]
    } else {
        &[Encoder::X264, Encoder::Nvenc, Encoder::Qsv][..]
    };
    encoders.iter().map(|&e| (name(e), opens(e))).collect()
}

/// Encodes a few frames of a test pattern to nothing, to see if the encoder
/// really opens on this machine — ffmpeg listing it is not the same thing.
fn opens(encoder: Encoder) -> bool {
    let mut command = Command::new("ffmpeg");
    command.args(["-hide_banner", "-loglevel", "error", "-nostdin"]);
    command.args(["-f", "lavfi", "-i", "testsrc=size=1280x720:rate=30"]);
    command.args(["-frames:v", "8"]);
    command.args(encoder_args(encoder));
    command.args(["-b:v", "6M", "-f", "null", "-"]);
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    command
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

fn capture_command(settings: &Settings, encoder: Encoder) -> Result<Command> {
    let mut command = Command::new("ffmpeg");
    command.args(["-hide_banner", "-loglevel", "warning", "-nostdin"]);
    command.args(["-f", "lavfi", "-i", &capture_input(settings)]);
    command.args(["-vf", &filter(encoder)]);
    command.args(encoder_args(encoder));

    let rate = settings.bitrate_bps.to_string();
    // The VBV buffer is the biggest latency lever: under CBR the encoder may
    // hold a frame back by up to bufsize/bitrate seconds to smooth the rate. A
    // 1 Mbit buffer at 6 Mbps is ~160 ms all by itself. Two frames' worth keeps
    // it near 30 ms; the cost is a harder-quantised keyframe, which the
    // one-second GOP makes infrequent.
    let bufsize = (settings.bitrate_bps / u32::from(settings.fps.max(1)) * 2).max(64_000);
    command.args(["-b:v", &rate, "-maxrate", &rate, "-bufsize", &bufsize.to_string()]);
    // A keyframe every second, since ffmpeg can't be asked for one on demand
    command.args(["-g", &settings.fps.to_string()]);
    // No frame reordering, and hand each packet off the moment it's done
    command.args(["-flags", "low_delay", "-muxdelay", "0", "-muxpreload", "0"]);

    command.args(["-an", "-f", "flv", "-flvflags", "no_duration_filesize"]);
    command.args(["-flush_packets", "1", "pipe:1"]);
    Ok(command)
}

/// Where the picture comes from. Windows Desktop Duplication for now; the other
/// platforms are filled in with their own milestones.
fn capture_input(settings: &Settings) -> String {
    if cfg!(target_os = "windows") {
        format!(
            "ddagrab=framerate={}:output_idx={}",
            settings.fps, settings.display
        )
    } else {
        // A clearly wrong input so ffmpeg fails loudly rather than silently
        // pretending capture works where it isn't built yet
        "nullsrc".into()
    }
}

/// Brings the captured frames to system memory, fits them to 1920×1080 keeping
/// the aspect ratio with black bars, and hands them over in the encoder's
/// pixel format. No GPU scaler works in the installed ffmpeg (no CUDA device,
/// and `scale_d3d11` won't configure for the display adapter), so the resize
/// is on the CPU; a native capture backend is where the GPU path belongs.
///
/// `area` averaging is both cheap and the right choice for shrinking a 4K
/// desktop to 1080p: each output pixel is the mean of the ones it covers, which
/// also softens the gradient banding an integer downscale would keep.
fn filter(encoder: Encoder) -> String {
    format!(
        "hwdownload,format=bgra,\
scale=1920:1080:force_original_aspect_ratio=decrease:flags=area,\
pad=1920:1080:(ow-iw)/2:(oh-ih)/2,\
format={}",
        pix_fmt(encoder)
    )
}

fn pix_fmt(encoder: Encoder) -> &'static str {
    match encoder {
        Encoder::X264 => "yuv420p",
        _ => "nv12",
    }
}

/// The encoder and the options that make its picture data what the goggles
/// expect. The common bitrate and keyframe options are added by the caller.
fn encoder_args(encoder: Encoder) -> Vec<String> {
    let args: &[&str] = match encoder {
        Encoder::X264 => &[
            "-c:v",
            "libx264",
            "-preset",
            "veryfast",
            "-tune",
            "zerolatency",
            "-profile:v",
            "high",
            "-pix_fmt",
            "yuv420p",
            "-x264-params",
            X264_PARAMS,
        ],
        // p5 over p4 for a little more quality at the same sustained rate;
        // spatial AQ spends bits on flat gradients, which is where banding
        // shows; rc-lookahead and delay 0 keep a frame from waiting on the
        // next, since latency is the whole point.
        Encoder::Nvenc => &[
            "-c:v",
            "h264_nvenc",
            "-preset",
            "p5",
            "-tune",
            "ull",
            "-profile:v",
            "high",
            "-rc",
            "cbr",
            "-bf",
            "0",
            "-refs",
            "1",
            "-slices",
            "1",
            "-coder",
            "cabac",
            "-aud",
            "0",
            "-spatial-aq",
            "1",
            "-aq-strength",
            "8",
            "-rc-lookahead",
            "0",
            "-delay",
            "0",
        ],
        Encoder::Qsv => &[
            "-c:v",
            "h264_qsv",
            "-preset",
            "veryfast",
            "-profile:v",
            "high",
            "-bf",
            "0",
            "-refs",
            "1",
            "-slices",
            "1",
            "-async_depth",
            "1",
            "-look_ahead",
            "0",
        ],
        Encoder::VideoToolbox => &[
            "-c:v",
            "h264_videotoolbox",
            "-profile:v",
            "high",
            "-coder",
            "cabac",
            "-bf",
            "0",
            "-realtime",
            "1",
        ],
        Encoder::Auto => &[],
    };
    args.iter().map(|s| s.to_string()).collect()
}

/// The name shown to the user.
fn name(encoder: Encoder) -> &'static str {
    match encoder {
        Encoder::Auto => "auto",
        Encoder::X264 => "x264",
        Encoder::Nvenc => "nvenc",
        Encoder::Qsv => "quick sync",
        Encoder::VideoToolbox => "videotoolbox",
    }
}
