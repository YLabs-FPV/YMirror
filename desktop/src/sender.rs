//! Ties a backend to the goggles: sends pictures, drops them under the rule in
//! `gate`, and reconnects forever when the connection ends. Reports
//! everything as events; it never prints.

pub mod gate;

use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::thread;
use std::time::{Duration, Instant};

use anyhow::Result;

use crate::backend::Backend;
use crate::goggles::Goggles;
use crate::{Event, Level};

use gate::Gate;

/// Between a lost connection and the next attempt.
const RETRY: Duration = Duration::from_secs(2);
const OVERSIZE_WARNING: Duration = Duration::from_secs(5);

/// Runs until `stop` is set or the backend ends. Each lost connection is
/// retried a couple of seconds later; the backend keeps running across
/// reconnects, and the first picture of every connection is a keyframe.
pub fn run(
    mut backend: Box<dyn Backend>,
    max_picture: usize,
    events: &Sender<Event>,
    stop: &AtomicBool,
) -> Result<()> {
    while !stop.load(Ordering::SeqCst) {
        let _ = events.send(Event::Connecting);
        match Goggles::open(events.clone()) {
            Ok(mut goggles) => {
                let _ = events.send(Event::Connected);
                session(backend.as_mut(), &mut goggles, max_picture, events, stop)?;
                let _ = events.send(Event::Disconnected);
            }
            Err(e) => {
                let _ = events.send(Event::Unreachable(e.to_string()));
            }
        }
        if stop.load(Ordering::SeqCst) {
            break;
        }
        wait(RETRY, stop);
    }
    Ok(())
}

/// One connection's worth of sending. Returns Ok when the connection ends (so
/// the caller reconnects) and Err only when the backend itself is finished.
fn session(
    backend: &mut dyn Backend,
    goggles: &mut Goggles,
    max_picture: usize,
    events: &Sender<Event>,
    stop: &AtomicBool,
) -> Result<()> {
    let mut gate = Gate::new();
    let mut warned_oversize: Option<Instant> = None;

    loop {
        if stop.load(Ordering::SeqCst) || goggles.is_dead() {
            return Ok(());
        }

        let picture = match backend.next_picture() {
            Ok(picture) => picture,
            Err(e) => {
                let _ = events.send(Event::Ended);
                return Err(e);
            }
        };

        if picture.data.len() > max_picture {
            lost(&mut gate, backend);
            let _ = events.send(Event::Dropped);
            if warned_oversize.is_none_or(|at| at.elapsed() >= OVERSIZE_WARNING) {
                warned_oversize = Some(Instant::now());
                let _ = events.send(Event::Notice {
                    level: Level::Warning,
                    text: format!(
                        "a {} KB picture is over the goggles' {} KB limit and was dropped; \
                         lower the bitrate if this keeps happening",
                        picture.data.len() / 1000,
                        max_picture / 1000
                    ),
                });
            }
            continue;
        }

        let (keyframe, data) = if gate.may_send(picture.keyframe) {
            (picture.keyframe, picture.data)
        } else if let Some(primer) = backend.primer() {
            // In place of this picture; the refresh repairs the difference
            (true, primer)
        } else {
            gate.dropped();
            backend.request_keyframe();
            let _ = events.send(Event::Dropped);
            continue;
        };

        match goggles.send_picture(keyframe, &data) {
            Ok(()) => {
                gate.sent(keyframe);
                if goggles.wants_keyframe() {
                    // The gate swaps the next picture for the primer
                    if backend.primer().is_some() {
                        gate.dropped();
                    } else {
                        backend.request_keyframe();
                    }
                }
            }
            // The goggles falling behind for a moment: drop this picture and
            // keep the connection, same as the gate's own drops
            Err(e) if e.kind() == io::ErrorKind::TimedOut => {
                lost(&mut gate, backend);
                let _ = events.send(Event::Dropped);
            }
            // Anything else means the link broke: let the connection end
            // and be retried
            Err(e) => {
                let _ = events.send(Event::Notice {
                    level: Level::Warning,
                    text: format!("couldn't send to the goggles: {e}"),
                });
                return Ok(());
            }
        }
    }
}

/// Intra refresh repairs a lost picture by itself; anything else waits for
/// a keyframe
fn lost(gate: &mut Gate, backend: &mut dyn Backend) {
    if backend.primer().is_none() {
        gate.dropped();
        backend.request_keyframe();
    }
}

/// Sleeps `total`, but wakes early once `stop` is set.
fn wait(total: Duration, stop: &AtomicBool) {
    let step = Duration::from_millis(100);
    let mut left = total;
    while left > Duration::ZERO && !stop.load(Ordering::SeqCst) {
        let nap = step.min(left);
        thread::sleep(nap);
        left -= nap;
    }
}
