//! The dropping rule, on its own so it can be tested without a socket or a
//! child process. Latency matters more than completeness, so the sender never
//! queues: a picture that can't go now is dropped, and nothing is sent until
//! the next keyframe — otherwise the Pi would decode a P-frame against a
//! picture it never got.

/// Tracks whether the next picture sent must be a keyframe.
pub struct Gate {
    awaiting_keyframe: bool,
}

impl Default for Gate {
    fn default() -> Self {
        Self::new()
    }
}

impl Gate {
    /// A fresh connection: the first picture must be a keyframe.
    pub fn new() -> Self {
        Self {
            awaiting_keyframe: true,
        }
    }

    /// Start over — after reconnecting, or when the Pi asks for a keyframe.
    pub fn reset(&mut self) {
        self.awaiting_keyframe = true;
    }

    /// Whether this picture may be offered to the socket. A non-keyframe while
    /// we are waiting for one is dropped here, before the socket is touched.
    pub fn may_send(&self, keyframe: bool) -> bool {
        keyframe || !self.awaiting_keyframe
    }

    /// Record that an offered picture reached the socket.
    pub fn sent(&mut self, keyframe: bool) {
        if keyframe {
            self.awaiting_keyframe = false;
        }
    }

    /// Record that an offered picture could not be sent, or that one was
    /// dropped before the socket: wait for a keyframe before sending again.
    pub fn dropped(&mut self) {
        self.awaiting_keyframe = true;
    }
}

#[cfg(test)]
#[path = "gate.test.rs"]
mod tests;
