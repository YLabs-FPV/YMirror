use std::io;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use super::control::Control;
use super::link::Link;
use super::presence::{Change, Presence};
use super::replies::Counters;
use super::video;

/// The goggles stall after a second or two on a clock that starts near
/// zero. The phone's runs in the billions of milliseconds, so ours does too
const CLOCK_FLOOR: u32 = 0x4000_0000;

/// Goggles in the simulator accept the start within milliseconds
const START_WAIT: Duration = Duration::from_millis(250);
const START_POLL: Duration = Duration::from_millis(5);

/// One stay in the goggles' simulator mode: the commands that start it,
/// the pings that keep it and the video
pub struct Session {
    link: Link,
    control: Control,
    replies: Arc<Counters>,
    presence: Presence,
    started: Option<Instant>,
    clock_base: u32,
    last_timestamp: Option<u64>,
    packets: u32,
    pictures: u64,
}

impl Session {
    pub fn new(link: Link, replies: Arc<Counters>) -> Self {
        let presence = if link.is_live() {
            Presence::since(replies.starts_accepted(), replies.pings_answered())
        } else {
            Presence::assumed()
        };
        Self {
            link,
            control: Control::new(),
            replies,
            presence,
            started: None,
            clock_base: 0,
            last_timestamp: None,
            packets: 0,
            pictures: 0,
        }
    }

    /// Starts over on a newly opened port, as the goggles do when they
    /// come back
    pub fn reconnect(&mut self, link: Link) {
        let pictures = self.pictures;
        *self = Self::new(link, Arc::clone(&self.replies));
        self.pictures = pictures;
    }

    pub fn is_started(&self) -> bool {
        self.started.is_some()
    }

    /// Ends the session without touching the port
    pub fn stop(&mut self) {
        self.control = Control::new();
        self.started = None;
        self.clock_base = 0;
        self.last_timestamp = None;
        self.packets = 0;
        self.presence = if self.link.is_live() {
            Presence::since(
                self.replies.starts_accepted(),
                self.replies.pings_answered(),
            )
        } else {
            Presence::assumed()
        };
    }

    /// Whether the goggles are in their simulator and have agreed to show
    /// our video. Until then pictures are wasted on them, and the first
    /// one after has to be a keyframe
    pub fn is_showing(&self) -> bool {
        self.presence.showing()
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
        // Long enough for the answer, so the keyframe in hand isn't wasted
        let deadline = Instant::now() + START_WAIT;
        while !self.is_showing() && Instant::now() < deadline {
            thread::sleep(START_POLL);
            self.watch();
        }
        if !self.is_showing() {
            println!("[goggles] not in the simulator yet, waiting for them");
        }
        Ok(())
    }

    fn watch(&mut self) {
        let starts = self.replies.starts_accepted();
        let pings = self.replies.pings_answered();
        match self.presence.watch(starts, pings) {
            Some(Change::Entered) => println!("[goggles] in the simulator"),
            Some(Change::Left) => println!("[goggles] left the simulator, waiting for them"),
            None => {}
        }
    }

    /// How long until the next ping is due. None before the start
    pub fn until_ping(&self) -> Option<Duration> {
        let elapsed = self.started?.elapsed();
        Some(self.control.next_ping().saturating_sub(elapsed))
    }

    /// Sends the pings that are due. They go by the clock rather than by
    /// the pictures, so they keep coming when the video stalls. Goggles
    /// that aren't showing our video are asked again with each round
    pub fn keep_alive(&mut self) -> io::Result<()> {
        let Some(started) = self.started else {
            return Ok(());
        };
        self.watch();
        let pings = self.control.due(started.elapsed());
        for ping in &pings {
            self.link.send(ping)?;
            self.presence.pinged();
        }
        if !pings.is_empty() && !self.is_showing() {
            let show = self.control.show();
            self.link.send(&show)?;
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

#[cfg(test)]
#[path = "session.test.rs"]
mod tests;
