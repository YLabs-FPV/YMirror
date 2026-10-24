mod backlog;
mod stats;

use std::collections::VecDeque;
use std::io;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};

use crate::cli::Options;
use crate::h264::conformer::Conformer;
use crate::input::Frame;
use crate::input::flv::Item;
use crate::input::net::{self, Peer};
use crate::input::source::{Event, Events, Source};
use crate::input::wire::{Level, State};
use crate::output::gadget;
use crate::output::link::Link;
use crate::output::replies::{Counters, Replies};
use crate::output::session::Session;
use crate::stopping;
use stats::Stats;

/// How often to look up from a quiet source, to notice Ctrl+C
const IDLE_POLL: Duration = Duration::from_secs(1);
const RESTART_PAUSE: Duration = Duration::from_millis(500);
const RECONNECT_PAUSE: Duration = Duration::from_secs(2);
/// A sender hears how things stand this often, and at once when they change
const STATUS_EVERY: Duration = Duration::from_secs(1);
/// Long enough for a keyframe asked for to get here before asking again
const KEYFRAME_ASK_EVERY: Duration = Duration::from_millis(500);
/// No video from any source for this long and the goggles are told to stop
const IDLE_STOP: Duration = Duration::from_secs(10);

/// Runs until Ctrl+C: one session with the goggles, and one source after
/// another feeding it. A source going away doesn't end the session
pub fn run(options: &Options) -> Result<()> {
    // Not for a dry run into a file
    if options.port.starts_with("/dev/") {
        gadget::ensure();
    }
    let counters = Arc::new(Counters::default());
    let link =
        connect(options, &counters).with_context(|| format!("couldn't open {}", options.port))?;
    let session = Session::new(link, Arc::clone(&counters));
    let mut relay = Relay::new(session, counters, options);

    let events = Events::new();
    // Sender apps come and go next to OBS, but not next to a given input
    if options.input.is_none() {
        match net::listen(&options.senders, events.sender()) {
            Ok(peer) => {
                println!("[sender] waiting on {}", options.senders);
                relay.peer = Some(peer);
            }
            Err(e) => eprintln!("[sender] can't wait on {}: {e}", options.senders),
        }
    }
    let address = options.input.as_deref().unwrap_or(&options.listen);
    while !stopping() {
        println!("[source] waiting on {address}");
        let source = Source::start(options, events.sender())?;
        relay.pump(&events)?;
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

/// Opens the port and starts reading what the goggles send back on it
fn connect(options: &Options, counters: &Arc<Counters>) -> io::Result<Link> {
    let link = Link::open(&options.port)?;
    if let Some(port) = link.reader()? {
        Replies::spawn(port, Arc::clone(counters), options.trace);
    }
    Ok(link)
}

struct Relay<'a> {
    options: &'a Options,
    counters: Arc<Counters>,
    session: Session,
    /// Set while the goggles are off the bus, to when to try them again
    reconnect_at: Option<Instant>,
    conformer: Conformer,
    queue: VecDeque<Frame>,
    /// After a gap the next picture sent has to be one that stands alone
    need_keyframe: bool,
    max_backlog: usize,
    stats: Stats,
    skipped: u32,
    /// The sender app, when they are being listened for
    peer: Option<Arc<Peer>>,
    told: Option<(State, Instant)>,
    asked_for_keyframe: Option<Instant>,
    /// When a frame last arrived, from any source
    last_frame: Option<Instant>,
    /// Set once ffmpeg's input ends, to stop `pump`'s own loop
    ended: bool,
}

impl<'a> Relay<'a> {
    fn new(session: Session, counters: Arc<Counters>, options: &'a Options) -> Self {
        Self {
            options,
            counters: Arc::clone(&counters),
            session,
            reconnect_at: None,
            conformer: Conformer::new(),
            queue: VecDeque::new(),
            need_keyframe: true,
            // Half a second of pictures
            max_backlog: ((options.fps / 2.0) as usize).max(2),
            stats: Stats::new(counters),
            skipped: 0,
            peer: None,
            told: None,
            asked_for_keyframe: None,
            last_frame: None,
            ended: false,
        }
    }

    /// Feeds the goggles until ffmpeg's input ends or we are told to stop
    fn pump(&mut self, source: &Events) -> Result<()> {
        self.queue.clear();
        self.need_keyframe = true;
        self.ended = false;
        while !self.ended && !stopping() {
            let wait = match self.reconnect_at {
                Some(_) => IDLE_POLL,
                None => self.session.until_ping().unwrap_or(IDLE_POLL),
            };
            if let Some(event) = source.wait(wait.min(IDLE_POLL)) {
                self.handle(event);
            }
            self.drain_pending(source);
            self.stop_if_idle();
            self.skip_backlog();
            if self.reconnect_at.is_some() {
                self.reconnect();
            } else if let Err(e) = self.feed(source) {
                eprintln!("[goggles] lost them ({e}), reconnecting");
                self.reconnect_at = Some(Instant::now() + RECONNECT_PAUSE);
            }
            self.tell_sender();
            self.stats.report(&self.session);
        }
        Ok(())
    }

    /// Everything already waiting, so a backlog shows as one
    fn drain_pending(&mut self, source: &Events) {
        while let Some(event) = source.pending() {
            self.handle(event);
        }
    }

    fn handle(&mut self, event: Event) {
        match event {
            Event::Items(items) => self.take(items),
            Event::Reset => {
                self.queue.clear();
                self.need_keyframe = true;
                // So a stream with the same faults hears of them again
                self.conformer = Conformer::new();
            }
            Event::Ended => self.ended = true,
            Event::SenderGone => {
                // Doesn't end the pump: OBS (or a reconnecting sender) can
                // still feed it
                self.queue.clear();
                self.need_keyframe = true;
                self.session.stop();
                println!("[goggles] sender gone, no longer pinging");
            }
        }
    }

    /// What a sender app is owed: what is wrong with its stream, how
    /// things stand with the goggles, and a request for a keyframe when
    /// they could show one now. The last is what spares it sending
    /// keyframes all the time
    fn tell_sender(&mut self) {
        let complaints = self.conformer.take_complaints();
        let Some(peer) = &self.peer else {
            return;
        };
        for (fatal, text) in complaints {
            let level = if fatal { Level::Fatal } else { Level::Warning };
            peer.notice(level, &text);
        }
        let state = if self.reconnect_at.is_some() || !self.counters.heard() {
            State::NoGoggles
        } else if self.session.is_showing() {
            State::Showing
        } else {
            State::Waiting
        };
        let due = self
            .told
            .is_none_or(|(last, at)| last != state || at.elapsed() >= STATUS_EVERY);
        if due {
            peer.status(state, self.session.pictures() as u32, self.skipped);
            self.told = Some((state, Instant::now()));
        }
        let asked_lately = self
            .asked_for_keyframe
            .is_some_and(|at| at.elapsed() < KEYFRAME_ASK_EVERY);
        if self.need_keyframe && state == State::Showing && !asked_lately {
            peer.need_keyframe();
            self.asked_for_keyframe = Some(Instant::now());
        }
    }

    fn feed(&mut self, source: &Events) -> io::Result<()> {
        self.send_queued(source)?;
        self.session.keep_alive()
    }

    /// Stops the goggles being pinged once nothing has fed them a frame for
    /// `IDLE_STOP`
    fn stop_if_idle(&mut self) {
        if !self.session.is_started() {
            return;
        }
        if self.last_frame.is_none_or(|at| at.elapsed() >= IDLE_STOP) {
            self.session.stop();
            println!(
                "[goggles] no video for {}s, no longer pinging",
                IDLE_STOP.as_secs()
            );
        }
    }

    /// The port is dead for good once the goggles have gone off the bus,
    /// even after they are back: it takes opening again, and a session
    /// from the start. Until that works the video goes nowhere
    fn reconnect(&mut self) {
        self.queue.clear();
        self.need_keyframe = true;
        if self.reconnect_at.is_some_and(|at| Instant::now() < at) {
            return;
        }
        match connect(self.options, &self.counters) {
            Ok(link) => {
                self.session.reconnect(link);
                self.reconnect_at = None;
                println!("[goggles] port open again");
            }
            Err(_) => self.reconnect_at = Some(Instant::now() + RECONNECT_PAUSE),
        }
    }

    fn take(&mut self, items: Vec<Item>) {
        for item in items {
            match item {
                Item::Config { sps, pps } => {
                    self.conformer.set_params(sps.as_deref(), pps.as_deref())
                }
                Item::Frame(frame) => {
                    self.last_frame = Some(Instant::now());
                    self.queue.push_back(frame);
                }
            }
        }
    }

    /// Late video is worse than missing video, so a backlog is never played
    fn skip_backlog(&mut self) {
        let cut = backlog::cut(&self.queue, self.max_backlog);
        self.queue.drain(..cut.skip);
        self.need_keyframe |= cut.need_keyframe;
        self.stats.skipped(cut.skip);
        self.skipped = self.skipped.wrapping_add(cut.skip as u32);
    }

    fn send_queued(&mut self, source: &Events) -> io::Result<()> {
        // Checked between pictures: stopping never cuts one in half
        while !stopping() && !self.ended {
            self.drain_pending(source);
            self.skip_backlog();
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
                self.session.start()?;
                println!("[goggles] first keyframe, session started");
            }
            self.session.keep_alive()?;
            // Once they are, they need a keyframe first
            if !self.session.is_showing() {
                self.need_keyframe = true;
                continue;
            }
            self.need_keyframe = false;
            self.session.send_picture(&picture.data)?;
            self.stats.sent(picture.data.len());
        }
        Ok(())
    }
}
