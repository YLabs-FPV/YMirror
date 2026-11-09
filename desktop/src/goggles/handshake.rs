//! Heartbeats, then identity, then simulator mode until the goggles accept
//! it, which they only do on the DJI Virtual Flight screen

use std::time::{Duration, Instant};

use super::duml::{Ack, Address, GOGGLES, Packet, SYSTEM};

const HEARTBEAT: (u8, u8) = (0x00, 0x00);
const IDENTITY: (u8, u8) = (0x00, 0xFF);
const SIMULATOR: (u8, u8) = (0x0B, 0x1A);

const HEARTBEAT_BODY: [u8; 6] = [0x00, 0x00, 0x20, 0x00, 0x00, 0x00];
const SIMULATOR_ON: [u8; 4] = [0x01, 0x01, 0x00, 0x00];

pub const HEARTBEAT_EVERY: Duration = Duration::from_millis(500);
/// Outside Virtual Flight, simulator mode gets no answer at all
const ASK_AGAIN: Duration = Duration::from_secs(1);
const SILENCE: Duration = Duration::from_millis(1500);
const FIRST_ANSWER: Duration = Duration::from_secs(4);
const FORGET: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Connecting,
    Identified,
    Ready,
}

#[derive(Debug, PartialEq)]
pub enum Change {
    Identified(String),
    Ready,
    SimulatorRefused(u8),
}

#[derive(Debug, PartialEq)]
pub struct Lost(pub &'static str);

struct Request {
    sequence: u16,
    receiver: Address,
    command: (u8, u8),
    sent_at: Instant,
}

pub struct Handshake {
    phase: Phase,
    sequence: u16,
    pending: Vec<Request>,
    started: Instant,
    last_answer: Option<Instant>,
    next_heartbeat: Instant,
    next_ask: Instant,
    refused: Option<u8>,
}

impl Handshake {
    pub fn new(now: Instant) -> Self {
        Self {
            phase: Phase::Connecting,
            sequence: 0,
            pending: Vec::new(),
            started: now,
            last_answer: None,
            next_heartbeat: now,
            next_ask: now,
            refused: None,
        }
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    /// Shared with video, so it skips requests still waiting for an answer
    pub fn next_sequence(&mut self) -> u16 {
        loop {
            let sequence = self.sequence;
            self.sequence = self.sequence.wrapping_add(1);
            if !self.pending.iter().any(|r| r.sequence == sequence) {
                return sequence;
            }
        }
    }

    pub fn poll(&mut self, now: Instant) -> Result<Vec<Packet>, Lost> {
        match self.last_answer {
            None if now.duration_since(self.started) >= FIRST_ANSWER => {
                return Err(Lost("the goggles don't answer"));
            }
            Some(at) if now.duration_since(at) >= SILENCE => {
                return Err(Lost("the goggles stopped answering"));
            }
            _ => {}
        }
        self.pending
            .retain(|r| now.duration_since(r.sent_at) < FORGET);

        let mut due = Vec::new();
        if now >= self.next_heartbeat {
            due.push(self.request(GOGGLES, HEARTBEAT, &HEARTBEAT_BODY, now));
            self.next_heartbeat = now + HEARTBEAT_EVERY;
        }
        if self.last_answer.is_some() && now >= self.next_ask {
            match self.phase {
                Phase::Connecting => due.push(self.request(SYSTEM, IDENTITY, &[0], now)),
                Phase::Identified => due.push(self.request(GOGGLES, SIMULATOR, &SIMULATOR_ON, now)),
                Phase::Ready => {}
            }
            self.next_ask = now + ASK_AGAIN;
        }
        Ok(due)
    }

    pub fn receive(&mut self, packet: &Packet, now: Instant) -> Option<Change> {
        if !packet.response {
            return None;
        }
        let i = self.pending.iter().position(|r| {
            r.sequence == packet.sequence
                && r.receiver == packet.sender
                && r.command == packet.command()
        })?;
        let request = self.pending.swap_remove(i);
        let status = packet.body.first().copied();

        match request.command {
            HEARTBEAT => {
                self.last_answer = Some(now);
                None
            }
            IDENTITY if self.phase == Phase::Connecting && status == Some(0) => {
                self.phase = Phase::Identified;
                self.next_ask = now;
                let text = String::from_utf8_lossy(&packet.body[1..]);
                Some(Change::Identified(
                    text.trim_end_matches('\0').trim().to_string(),
                ))
            }
            SIMULATOR if self.phase == Phase::Identified => match status {
                Some(0) => {
                    self.phase = Phase::Ready;
                    Some(Change::Ready)
                }
                Some(code) if self.refused != Some(code) => {
                    self.refused = Some(code);
                    Some(Change::SimulatorRefused(code))
                }
                _ => None,
            },
            _ => None,
        }
    }

    fn request(
        &mut self,
        receiver: Address,
        command: (u8, u8),
        body: &[u8],
        now: Instant,
    ) -> Packet {
        let sequence = self.next_sequence();
        self.pending.push(Request {
            sequence,
            receiver,
            command,
            sent_at: now,
        });
        Packet::request(receiver, sequence, command, Ack::AfterExecution, body)
    }
}

#[cfg(test)]
#[path = "handshake.test.rs"]
mod tests;
