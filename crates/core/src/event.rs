use serde::{Deserialize, Serialize};

use crate::Error;
use crate::ids::{DeviceId, SourceId, TrackId};
use crate::model::Availability;
use crate::player::PlaybackState;

/// Where a change came from. Changes with a remote origin are applied but not
/// re-broadcast to the hub, which prevents sync echo loops.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "device", rename_all = "snake_case")]
pub enum Origin {
    Local,
    Remote(DeviceId),
}

/// Every bus event is wrapped. `seq` increases by one per event, so a subscriber
/// that sees a gap knows it missed events and must re-fetch a snapshot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EventEnvelope {
    pub seq: u64,
    pub at_unix_ms: u64,
    pub origin: Origin,
    pub event: EngineEvent,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum EngineEvent {
    /// `None` when the queue ran out or was cleared.
    TrackChanged {
        track: Option<TrackId>,
    },
    /// Fetch the queue snapshot; `revision` increases on every change.
    QueueUpdated {
        revision: u64,
    },
    PlaybackStateChanged {
        state: PlaybackState,
    },
    DeviceSwitched {
        active: DeviceId,
    },
    SourceAvailabilityChanged {
        source: SourceId,
        availability: Availability,
    },
    DownloadProgress {
        track: TrackId,
        done_bytes: u64,
        total_bytes: Option<u64>,
    },
    DownloadFinished {
        track: TrackId,
    },
    DownloadFailed {
        track: TrackId,
        error: Error,
    },
    /// The track selected last couldn't be loaded. Playback is in `Error`; the UI
    /// offers Retry or Skip.
    PlaybackFailed {
        track: TrackId,
        error: Error,
    },
    /// A song that can't be played was passed over for the one after it. Why is also in
    /// the `PlaybackFailed` just before.
    SongSkipped {
        track: TrackId,
        error: Error,
    },
    LibraryChanged,
    /// A non-fatal problem to surface in the UI.
    Warning {
        message: String,
    },
}
