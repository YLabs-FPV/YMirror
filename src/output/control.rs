use std::time::Duration;

use super::duml::{COMMAND_PORT, FLAGS_REQUEST, build, wrap};

/// The goggles' side of the video link, where everything we send goes
const GOGGLES: u8 = 0x1C;

const CMD_SET_GENERAL: u8 = 0x00;
const CMD_PING: u8 = 0x00;
const CMD_VERSION: u8 = 0xFF;
const CMD_INFO: u8 = 0x4F;
const CMD_SET_VIDEO: u8 = 0x0B;
/// With `START` as its payload, what makes the goggles show our video
const CMD_START: u8 = 0x1A;

const PING: [u8; 6] = [0x00, 0x00, 0x20, 0x00, 0x00, 0x00];
const INFO: [u8; 9] = [0x04, 0, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF];
const START: [u8; 4] = [0x01, 0x01, 0x00, 0x00];

const PING_EVERY: Duration = Duration::from_millis(500);
/// Further behind than this and the missed pings are skipped, not sent in
/// a burst
const MAX_LATE: Duration = Duration::from_secs(2);

/// The commands of a session, as the phone app sends them. One counter
/// numbers them all
pub struct Control {
    seq: u16,
    /// When the next ping is due, since the session started
    next_ping: Duration,
}

impl Control {
    pub fn new() -> Self {
        Self {
            seq: 0x0200,
            next_ping: PING_EVERY,
        }
    }

    fn request(&mut self, dst: u8, cmd_set: u8, cmd_id: u8, payload: &[u8]) -> Vec<u8> {
        let frame = build(dst, self.seq, FLAGS_REQUEST, cmd_set, cmd_id, payload);
        self.seq = self.seq.wrapping_add(1);
        wrap(COMMAND_PORT, &frame)
    }

    fn ping(&mut self) -> Vec<u8> {
        self.request(GOGGLES, CMD_SET_GENERAL, CMD_PING, &PING)
    }

    /// What goes out ahead of the first picture. Only the last one is
    /// needed for a picture; the two before it the goggles answer with
    /// their firmware version and details, which is worth having in the log
    pub fn start(&mut self) -> Vec<Vec<u8>> {
        vec![
            self.ping(),
            self.request(0x3C, CMD_SET_GENERAL, CMD_VERSION, &[0x00]),
            self.request(0xBC, CMD_SET_GENERAL, CMD_INFO, &INFO),
            self.show(),
        ]
    }

    /// Asks for our video to be shown. Sent again for as long as it goes
    /// unanswered, which is as long as the goggles are in their menu
    pub fn show(&mut self) -> Vec<u8> {
        self.request(GOGGLES, CMD_SET_VIDEO, CMD_START, &START)
    }

    pub fn next_ping(&self) -> Duration {
        self.next_ping
    }

    /// The pings due by `elapsed`. They are how the goggles know we are
    /// still here: a session that never pinged leaves them stuck in the
    /// simulator until they are restarted
    pub fn due(&mut self, elapsed: Duration) -> Vec<Vec<u8>> {
        if elapsed.saturating_sub(self.next_ping) > MAX_LATE {
            self.next_ping = elapsed;
        }
        let mut pings = Vec::new();
        while elapsed >= self.next_ping {
            self.next_ping += PING_EVERY;
            pings.push(self.ping());
        }
        pings
    }
}

#[cfg(test)]
#[path = "control.test.rs"]
mod tests;
