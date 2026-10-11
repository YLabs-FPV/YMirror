use std::io;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use super::control::Control;
use super::link::Link;
use super::video;

/// The goggles stall after a second or two on a clock that starts near
/// zero. The phone's runs in the billions of milliseconds, so ours does too
const CLOCK_FLOOR: u32 = 0x4000_0000;

/// One stay in the goggles' simulator mode: the commands that start it,
/// the pings that keep it and the video
pub struct Session {
    link: Link,
    control: Control,
    started: Option<Instant>,
    clock_base: u32,
    last_timestamp: Option<u64>,
    packets: u32,
    pictures: u64,
}

impl Session {
    pub fn new(link: Link) -> Self {
        Self {
            link,
            control: Control::new(),
            started: None,
            clock_base: 0,
            last_timestamp: None,
            packets: 0,
            pictures: 0,
        }
    }

    pub fn is_started(&self) -> bool {
        self.started.is_some()
    }

    /// Pictures sent since the start
    pub fn pictures(&self) -> u64 {
        self.pictures
    }

    pub fn start(&mut self) -> io::Result<()> {
        for command in self.control.start() {
            self.link.send(&command)?;
        }
        let now = SystemTime::now().duration_since(UNIX_EPOCH);
        let millis = now.map_or(0, |since| since.as_millis());
        self.clock_base = millis as u32 | CLOCK_FLOOR;
        self.started = Some(Instant::now());
        Ok(())
    }

    /// How long until the next ping is due. None before the start
    pub fn until_ping(&self) -> Option<Duration> {
        let elapsed = self.started?.elapsed();
        Some(self.control.next_ping().saturating_sub(elapsed))
    }

    /// Sends the pings that are due. They go by the clock rather than by
    /// the pictures, so they keep coming when the video stalls
    pub fn keep_alive(&mut self) -> io::Result<()> {
        let Some(started) = self.started else {
            return Ok(());
        };
        for ping in self.control.due(started.elapsed()) {
            self.link.send(&ping)?;
        }
        Ok(())
    }

    /// Stamped with the moment it is sent: the goggles show a picture when
    /// its time comes, and for live video that is now
    pub fn send_picture(&mut self, picture: &[u8]) -> io::Result<()> {
        let elapsed = self.started.map_or(0, |at| at.elapsed().as_millis() as u64);
        // Never the same stamp twice, even for pictures sent back to back
        let timestamp = match self.last_timestamp {
            Some(last) => elapsed.max(last + 1),
            None => elapsed,
        };
        self.last_timestamp = Some(timestamp);
        let stamp = self.clock_base.wrapping_add(timestamp as u32);
        for packet in video::packets(picture, self.packets, stamp) {
            self.link.send(&packet)?;
            self.packets = self.packets.wrapping_add(1);
        }
        self.pictures += 1;
        Ok(())
    }
}
