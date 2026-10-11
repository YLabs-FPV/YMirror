use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::output::replies::Counters;
use crate::output::session::Session;

const EVERY: Duration = Duration::from_secs(5);

/// The line logged every few seconds while a session runs
pub struct Stats {
    counters: Arc<Counters>,
    since: Instant,
    pictures: u32,
    bytes: usize,
    skipped: usize,
}

impl Stats {
    pub fn new(counters: Arc<Counters>) -> Self {
        Self {
            counters,
            since: Instant::now(),
            pictures: 0,
            bytes: 0,
            skipped: 0,
        }
    }

    pub fn sent(&mut self, bytes: usize) {
        self.pictures += 1;
        self.bytes += bytes;
    }

    pub fn skipped(&mut self, pictures: usize) {
        self.skipped += pictures;
    }

    pub fn report(&mut self, session: &Session) {
        let seconds = self.since.elapsed().as_secs_f64();
        if seconds < EVERY.as_secs_f64() {
            return;
        }
        if session.is_started() {
            let (ping_acks, frames) = self.counters.take();
            println!(
                "[video] {:.1} fps, {:.2} Mbps, {} skipped, {} sent in all; \
                 goggles: {ping_acks} ping acks, {frames} frames",
                self.pictures as f64 / seconds,
                self.bytes as f64 * 8.0 / seconds / 1e6,
                self.skipped,
                session.pictures(),
            );
        }
        self.since = Instant::now();
        (self.pictures, self.bytes, self.skipped) = (0, 0, 0);
    }
}
