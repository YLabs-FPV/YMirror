/// This many pings in a row without an answer and the goggles have left
const LOST_AFTER: u32 = 6;

#[derive(Debug, PartialEq)]
pub enum Change {
    Entered,
    Left,
}

/// Whether the goggles are in their simulator and showing our video. The
/// part of them we talk to only exists there: in the menu it answers
/// neither the start command nor the pings
#[derive(Default)]
pub struct Presence {
    /// Taken for granted, on a link with nobody to answer
    assumed: bool,
    showing: bool,
    starts_seen: u32,
    pings_seen: u32,
    unanswered: u32,
}

impl Presence {
    /// Counting only what is answered from here on
    pub fn since(starts: u32, pings: u32) -> Self {
        Self {
            starts_seen: starts,
            pings_seen: pings,
            ..Self::default()
        }
    }

    /// For a link with nobody on it to answer
    pub fn assumed() -> Self {
        Self {
            assumed: true,
            showing: true,
            ..Self::default()
        }
    }

    pub fn showing(&self) -> bool {
        self.showing
    }

    /// A ping went out
    pub fn pinged(&mut self) {
        self.unanswered += 1;
    }

    /// Takes the counts of accepted start commands and answered pings so
    /// far. Entering takes a start accepted since the last look, so one
    /// from before they left doesn't count
    pub fn watch(&mut self, starts: u32, pings: u32) -> Option<Change> {
        if self.assumed {
            return None;
        }
        if pings != self.pings_seen {
            self.pings_seen = pings;
            self.unanswered = 0;
        }
        let accepted = starts != self.starts_seen;
        self.starts_seen = starts;
        if !self.showing && accepted {
            self.showing = true;
            self.unanswered = 0;
            return Some(Change::Entered);
        }
        if self.showing && self.unanswered >= LOST_AFTER {
            self.showing = false;
            return Some(Change::Left);
        }
        None
    }
}

#[cfg(test)]
#[path = "presence.test.rs"]
mod tests;
