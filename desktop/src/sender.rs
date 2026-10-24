//! Ties a backend to the link: sends pictures, drops them under the rule in
//! `gate`, answers the Pi's keyframe requests, and reconnects forever when the
//! connection ends. Reports everything as events; it never prints.

pub mod gate;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::thread;
use std::time::{Duration, Instant};

use anyhow::Result;

use crate::backend::Backend;
use crate::link::Link;
use crate::{Event, Settings};

use gate::Gate;

/// How long with nothing sent before an Alive goes out, so the Pi's five-second
/// silence timer never fires while we are merely idle.
const IDLE: Duration = Duration::from_secs(1);
/// Between a lost connection and the next attempt.
const RETRY: Duration = Duration::from_secs(2);

/// Runs until `stop` is set or the backend ends. Each lost connection is
/// retried a couple of seconds later; the backend keeps running across
/// reconnects, and the first picture of every connection is a keyframe.
pub fn run(
    mut backend: Box<dyn Backend>,
    settings: &Settings,
    events: &Sender<Event>,
    stop: &AtomicBool,
) -> Result<()> {
    while !stop.load(Ordering::SeqCst) {
        let _ = events.send(Event::Connecting {
            pi: settings.pi.clone(),
        });
        match Link::connect(
            &settings.pi,
            settings.width,
            settings.height,
            settings.fps,
            &settings.name,
            events.clone(),
        ) {
            Ok(mut link) => {
                let _ = events.send(Event::Connected);
                session(backend.as_mut(), &mut link, events, stop)?;
                let _ = events.send(Event::Disconnected);
            }
            Err(e) => {
                let _ = events.send(Event::Unreachable(format!("{e:#}")));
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
    link: &mut Link,
    events: &Sender<Event>,
    stop: &AtomicBool,
) -> Result<()> {
    let mut gate = Gate::new();
    let mut last_write = Instant::now();

    loop {
        if stop.load(Ordering::SeqCst) || link.is_dead() {
            return Ok(());
        }
        if link.take_keyframe_request() {
            gate.reset();
            backend.request_keyframe();
        }
        if last_write.elapsed() >= IDLE {
            if link.send_alive().is_err() {
                return Ok(());
            }
            last_write = Instant::now();
        }

        let picture = match backend.next_picture() {
            Ok(picture) => picture,
            Err(e) => {
                let _ = events.send(Event::Ended);
                return Err(e);
            }
        };

        if !gate.may_send(picture.keyframe) {
            gate.dropped();
            backend.request_keyframe();
            let _ = events.send(Event::Dropped);
            continue;
        }

        match link.send_picture(picture.keyframe, picture.timestamp, &picture.data) {
            Ok(()) => {
                gate.sent(picture.keyframe);
                last_write = Instant::now();
            }
            // The socket took too long, likely the Pi or goggles falling
            // behind for a moment: drop this picture and keep the
            // connection, same as the gate's own drops
            Err(e) if crate::link::is_stall(&e) => {
                gate.dropped();
                backend.request_keyframe();
                let _ = events.send(Event::Dropped);
            }
            // Anything else means the socket broke: let the connection end
            // and be retried
            Err(_) => return Ok(()),
        }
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
