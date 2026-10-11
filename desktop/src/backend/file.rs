//! Plays a prepared FLV file as if it were a live capture. Used to exercise
//! the link and the sender before any screen-capture backend exists: the file
//! is produced once by ffmpeg with the real encoder settings, then replayed at
//! its frame rate, looping so the stream never ends.

use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};

use super::flv::{Item, Reader};
use super::{Assembler, Backend, Picture};

pub struct FileBackend {
    /// Each picture as (keyframe, Annex B), decoded once up front
    pictures: Vec<(bool, Vec<u8>)>,
    /// Where a replay restarts: the first keyframe, so the loop stays decodable
    loop_to: usize,
    next: usize,
    gap: Duration,
    started: Instant,
    due: Instant,
}

impl FileBackend {
    pub fn start(path: &Path, fps: u16) -> Result<Self> {
        let bytes =
            std::fs::read(path).with_context(|| format!("couldn't read {}", path.display()))?;
        let items = Reader::new().push(&bytes)?;

        let mut assembler = Assembler::new();
        let mut pictures = Vec::new();
        for item in items {
            match item {
                Item::Config { sps, pps } => assembler.config(sps, pps),
                Item::Frame(nals) => {
                    if let Some(picture) = assembler.assemble(&nals) {
                        pictures.push(picture);
                    }
                }
            }
        }

        let loop_to = pictures
            .iter()
            .position(|(keyframe, _)| *keyframe)
            .context("the file holds no keyframe to start from")?;
        if fps == 0 {
            bail!("a frame rate of zero can't be played");
        }

        let now = Instant::now();
        Ok(Self {
            pictures,
            loop_to,
            next: loop_to,
            gap: Duration::from_secs_f64(1.0 / fps as f64),
            started: now,
            due: now,
        })
    }
}

impl Backend for FileBackend {
    fn next_picture(&mut self) -> Result<Picture> {
        let now = Instant::now();
        if self.due > now {
            thread::sleep(self.due - now);
        }
        // Keep to the frame rate, but don't try to catch up a long stall
        self.due = (self.due + self.gap).max(Instant::now() - self.gap);

        let (keyframe, data) = self.pictures[self.next].clone();
        self.next += 1;
        if self.next >= self.pictures.len() {
            self.next = self.loop_to;
        }

        Ok(Picture {
            data,
            keyframe,
            timestamp: self.started.elapsed().as_millis() as u32,
        })
    }

    /// A prepared file can't be asked for a keyframe; the sender waits for the
    /// next one the file reaches on its own.
    fn request_keyframe(&mut self) -> bool {
        false
    }

    fn set_bitrate(&mut self, _bits_per_second: u32) -> bool {
        false
    }
}
