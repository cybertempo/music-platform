//! The Rust ↔ Dart playback boundary.
//!
//! Rust (the engine) owns *what* plays: queue, resolution, filters. Dart owns the
//! media_kit player and is the source of truth for *where* playback is (position).
//! Rust sends [`PlayerCommand`]s; Dart reports [`PlayerEvent`]s. Every command and
//! event that concerns a track carries the [`QueueEntryId`], so late events from a
//! previous track are recognised and dropped. The same entry can be loaded more than
//! once, so each Load has a number too, and what Dart says comes as a [`PlayerReport`].

use serde::{Deserialize, Serialize};

use crate::ids::QueueEntryId;
use crate::stream::StreamLocation;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum PlayerCommand {
    /// Replaces what the player holds, including any preload.
    Load {
        /// Counts up from 1. Reports about this load carry it.
        load: u32,
        entry: QueueEntryId,
        location: StreamLocation,
        start_ms: u64,
        autoplay: bool,
    },
    /// Prepare the next track for gapless handoff (media_kit playlist append).
    Preload {
        entry: QueueEntryId,
        location: StreamLocation,
    },
    ClearPreload,
    Play,
    Pause,
    Seek {
        position_ms: u64,
    },
    /// Stops and drops the current track and any preload.
    Stop,
    /// 0.0–1.0 linear, applied after filters.
    SetVolume {
        volume: f32,
    },
    /// Full `af` chain from [`crate::compose_af`].
    SetFilters {
        af: String,
    },
    /// mpv `af-command`. On mpv 0.35.1 it reaches every filter of the graph labelled
    /// `label`, so it can't move one EQ band; use [`Self::SetFilters`] for that.
    FilterCommand {
        label: String,
        param: String,
        value: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlaybackState {
    Idle,
    Loading,
    Buffering,
    Playing,
    Paused,
    Ended,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlayerErrorKind {
    /// HTTP 403/410 or similar: the URL expired or was rejected. The engine
    /// re-resolves once and resumes at the last known position.
    Forbidden,
    Network,
    /// The data isn't playable (bad file, unsupported codec).
    Decode,
    Other,
}

/// A [`PlayerEvent`] on its way from the player. Reports may arrive late and in another
/// order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlayerReport {
    /// The number of the Load it is about. 0 before the first one and after Stop.
    pub load: u32,
    /// Counts up with every report.
    pub seq: u32,
    pub event: PlayerEvent,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum PlayerEvent {
    State {
        entry: Option<QueueEntryId>,
        state: PlaybackState,
    },
    /// Sent about once a second while playing and after every seek.
    /// `sampled_at_unix_ms` lets sync and the UI extrapolate without drift.
    Position {
        entry: QueueEntryId,
        position_ms: u64,
        sampled_at_unix_ms: u64,
    },
    Duration {
        entry: QueueEntryId,
        duration_ms: u64,
    },
    /// The player moved to the preloaded entry by itself (gapless).
    AdvancedTo {
        entry: QueueEntryId,
    },
    Ended {
        entry: QueueEntryId,
    },
    Error {
        entry: Option<QueueEntryId>,
        kind: PlayerErrorKind,
        message: String,
    },
}
