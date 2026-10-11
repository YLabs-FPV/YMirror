mod backlog;
mod stats;

use std::collections::VecDeque;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use anyhow::{Context, Result};

use crate::cli::Options;
use crate::h264::conformer::Conformer;
use crate::input::Frame;
use crate::input::flv::Item;
use crate::input::source::{Event, Source};
use crate::output::gadget;
use crate::output::link::Link;
use crate::output::replies::{Counters, Replies};
use crate::output::session::Session;
use crate::stopping;
use stats::Stats;

/// How often to look up from a quiet source, to notice Ctrl+C
const IDLE_POLL: Duration = Duration::from_secs(1);
const RESTART_PAUSE: Duration = Duration::from_millis(500);

/// Runs until Ctrl+C: one session with the goggles, and one source after
/// another feeding it. A source going away doesn't end the session
pub fn run(options: &Options) -> Result<()> {
    // Not for a dry run into a file
    if options.port.starts_with("/dev/") {
        gadget::ensure();
    }
    let link =
        Link::open(&options.port).with_context(|| format!("couldn't open {}", options.port))?;
    let counters = Arc::new(Counters::default());
    if let Some(port) = link.reader()? {
        Replies::spawn(port, Arc::clone(&counters));
    }
    let mut relay = Relay::new(Session::new(link), counters, options.fps);

    let address = options.input.as_deref().unwrap_or(&options.listen);
    while !stopping() {
        println!("[source] waiting on {address}");
        let source = Source::start(options)?;
        relay.pump(&source)?;
        if stopping() {
            source.finish(true);
            break;
        }
        println!("[source] ended (ffmpeg exit {})", source.finish(false));
        if options.once {
            break;
        }
        thread::sleep(RESTART_PAUSE);
    }
    println!(
        "[goggles] stopped after {} pictures",
        relay.session.pictures()
    );
    Ok(())
}

struct Relay {
    session: Session,
    conformer: Conformer,
    queue: VecDeque<Frame>,
    /// After a gap the next picture sent has to be one that stands alone
    need_keyframe: bool,
    max_backlog: usize,
    stats: Stats,
}

impl Relay {
    fn new(session: Session, counters: Arc<Counters>, fps: f64) -> Self {
        Self {
            session,
            conformer: Conformer::new(),
            queue: VecDeque::new(),
            need_keyframe: true,
            // Half a second of pictures
            max_backlog: ((fps / 2.0) as usize).max(2),
            stats: Stats::new(counters),
        }
    }

    /// Feeds the goggles from `source` until it ends or we are told to stop
    fn pump(&mut self, source: &Source) -> Result<()> {
        self.queue.clear();
        self.need_keyframe = true;
        let mut ended = false;
        while !ended && !stopping() {
            let wait = self.session.until_ping().unwrap_or(IDLE_POLL);
            let mut event = source.wait(wait.min(IDLE_POLL));
            // Everything that has arrived, so a backlog shows as one
            while let Some(arrived) = event {
                match arrived {
                    Event::Items(items) => self.take(items),
                    Event::Ended => ended = true,
                }
                event = source.pending();
            }
            self.skip_backlog();
            self.send_queued()?;
            self.session.keep_alive()?;
            self.stats.report(&self.session);
        }
        Ok(())
    }

    fn take(&mut self, items: Vec<Item>) {
        for item in items {
            match item {
                Item::Config { sps, pps } => {
                    self.conformer.set_params(sps.as_deref(), pps.as_deref())
                }
                Item::Frame(frame) => self.queue.push_back(frame),
            }
        }
    }

    /// Late video is worse than missing video, so a backlog is never played
    fn skip_backlog(&mut self) {
        let cut = backlog::cut(&self.queue, self.max_backlog);
        self.queue.drain(..cut.skip);
        self.need_keyframe |= cut.need_keyframe;
        self.stats.skipped(cut.skip);
    }

    fn send_queued(&mut self) -> Result<()> {
        // Checked between pictures: stopping never cuts one in half
        while !stopping() {
            let Some(frame) = self.queue.pop_front() else {
                break;
            };
            let Some(picture) = self.conformer.conform(&frame) else {
                continue;
            };
            if self.need_keyframe && !picture.keyframe {
                continue;
            }
            if !self.session.is_started() {
                self.session.start().context("lost the goggles")?;
                println!("[goggles] first keyframe, session started");
            }
            self.need_keyframe = false;
            self.session.keep_alive().context("lost the goggles")?;
            self.session
                .send_picture(&picture.data)
                .context("lost the goggles")?;
            self.stats.sent(picture.data.len());
        }
        Ok(())
    }
}
