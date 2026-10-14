use std::io::Read;
use std::path::Path;
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Duration;

use anyhow::{Context, Result};

use super::flv::{Item, Reader};
use crate::cli::Options;

pub enum Event {
    Items(Vec<Item>),
    /// A new stream begins: what is queued belongs to the one before
    Reset,
    /// ffmpeg's input is over
    Ended,
    /// A sender app's connection ended, after it had said Hello. Unlike
    /// `Ended`, this doesn't restart the source
    SenderGone,
}

/// Where everything that feeds the relay arrives, whichever way it came
pub struct Events {
    sender: Sender<Event>,
    receiver: Receiver<Event>,
}

impl Events {
    pub fn new() -> Self {
        let (sender, receiver) = mpsc::channel();
        Self { sender, receiver }
    }

    pub fn sender(&self) -> Sender<Event> {
        self.sender.clone()
    }

    /// None when nothing arrived in time
    pub fn wait(&self, timeout: Duration) -> Option<Event> {
        self.receiver.recv_timeout(timeout).ok()
    }

    /// What else is already waiting
    pub fn pending(&self) -> Option<Event> {
        self.receiver.try_recv().ok()
    }
}

/// ffmpeg, taking the video from OBS or from wherever --input says
pub struct Source {
    child: Child,
}

impl Source {
    pub fn start(options: &Options, events: Sender<Event>) -> Result<Self> {
        let mut child = command(options)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .spawn()
            .context("couldn't start ffmpeg")?;
        let output = child.stdout.take().context("ffmpeg has no output")?;
        thread::spawn(move || read(output, events));
        Ok(Self { child })
    }

    /// ffmpeg's exit code
    pub fn finish(mut self, kill: bool) -> i32 {
        if kill {
            let _ = self.child.kill();
        }
        self.child
            .wait()
            .ok()
            .and_then(|status| status.code())
            .unwrap_or(-1)
    }
}

fn command(options: &Options) -> Command {
    let mut ffmpeg = Command::new("ffmpeg");
    ffmpeg.args(["-hide_banner", "-loglevel", "warning", "-nostdin"]);
    ffmpeg.args(["-flags", "low_delay"]);
    match &options.input {
        // A file at the speed it plays at, not the speed it reads at
        Some(file) if Path::new(file).is_file() => ffmpeg.args(["-re", "-i", file]),
        Some(url) => ffmpeg.args(["-i", url]),
        // RTMP sends the parameter sets up front, so ffmpeg's five seconds
        // of probing aren't needed. Not "-fflags nobuffer": that throws away
        // the pictures read while probing
        None => ffmpeg
            .args(["-analyzeduration", "100000", "-probesize", "32768"])
            .args(["-listen", "1", "-i", &options.listen]),
    };
    ffmpeg.args(["-map", "0:v:0", "-c:v", "copy", "-an", "-f", "flv"]);
    ffmpeg.args(["-flvflags", "no_duration_filesize"]);
    ffmpeg.args(["-flush_packets", "1", "pipe:1"]);
    ffmpeg
}

fn read(mut output: ChildStdout, tx: Sender<Event>) {
    let mut flv = Reader::new();
    let mut chunk = vec![0u8; 1 << 20];
    loop {
        let n = match output.read(&mut chunk) {
            Ok(n) if n > 0 => n,
            _ => break,
        };
        match flv.push(&chunk[..n]) {
            Ok(items) if items.is_empty() => {}
            Ok(items) => {
                if tx.send(Event::Items(items)).is_err() {
                    return;
                }
            }
            Err(e) => {
                eprintln!("[source] {e}");
                break;
            }
        }
    }
    let _ = tx.send(Event::Ended);
}
