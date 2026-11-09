//! Turns the sender library's [`Event`] into JSON the frontend can switch on.
//! Kept separate from `ymirror_send` so that crate stays free of a serde
//! dependency; this is the only place that needs one.

use serde::Serialize;
use ymirror_send::{Event, Level, State};

#[derive(Serialize, Clone)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum UiEvent {
    Connecting,
    Unreachable { reason: String },
    Connected,
    Identified,
    Disconnected,
    Status { state: UiState, shown: u32 },
    Notice { level: UiLevel, text: String },
    Dropped,
    Backend { message: String },
    Ended,
}

#[derive(Serialize, Clone, Copy)]
#[serde(rename_all = "snake_case")]
pub enum UiState {
    Waiting,
    Showing,
}

#[derive(Serialize, Clone, Copy)]
#[serde(rename_all = "snake_case")]
pub enum UiLevel {
    Info,
    Warning,
    Fatal,
}

impl From<&Event> for UiEvent {
    fn from(event: &Event) -> Self {
        match event {
            Event::Connecting => UiEvent::Connecting,
            Event::Unreachable(reason) => UiEvent::Unreachable {
                reason: reason.clone(),
            },
            Event::Connected => UiEvent::Connected,
            Event::Identified => UiEvent::Identified,
            Event::Disconnected => UiEvent::Disconnected,
            Event::Status { state, shown } => UiEvent::Status {
                state: (*state).into(),
                shown: *shown,
            },
            Event::Notice { level, text } => UiEvent::Notice {
                level: (*level).into(),
                text: text.clone(),
            },
            Event::Dropped => UiEvent::Dropped,
            Event::Backend(message) => UiEvent::Backend {
                message: message.clone(),
            },
            Event::Ended => UiEvent::Ended,
        }
    }
}

impl From<State> for UiState {
    fn from(state: State) -> Self {
        match state {
            State::Waiting => UiState::Waiting,
            State::Showing => UiState::Showing,
        }
    }
}

impl From<Level> for UiLevel {
    fn from(level: Level) -> Self {
        match level {
            Level::Info => UiLevel::Info,
            Level::Warning => UiLevel::Warning,
            Level::Fatal => UiLevel::Fatal,
        }
    }
}
