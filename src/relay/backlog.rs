use std::collections::VecDeque;

use crate::h264::is_keyframe;
use crate::input::Frame;

#[derive(Debug, PartialEq)]
pub struct Cut {
    /// Pictures to drop from the front of the queue
    pub skip: usize,
    /// Nothing left to decode from: wait for the next keyframe
    pub need_keyframe: bool,
}

/// What to drop from a queue that has built up. Pictures depend on the
/// ones before them, so the only places to jump to are keyframes: the
/// newest one waiting, or failing that the next to arrive
pub fn cut(queue: &VecDeque<Frame>, max_backlog: usize) -> Cut {
    let newest_keyframe = queue.iter().rposition(|frame| is_keyframe(frame));
    match newest_keyframe {
        Some(at) if at > 0 => Cut {
            skip: at,
            need_keyframe: false,
        },
        // Short of that, a few pictures behind catch up by themselves
        _ if queue.len() > max_backlog => Cut {
            skip: queue.len(),
            need_keyframe: true,
        },
        _ => Cut {
            skip: 0,
            need_keyframe: false,
        },
    }
}

#[cfg(test)]
#[path = "backlog.test.rs"]
mod tests;
