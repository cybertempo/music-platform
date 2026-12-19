//! WebSocket messages between devices and the self-hosted hub. Shared by
//! `hub-client` and `server/` so the two can't drift. JSON text frames.
//!
//! Phase 1 stub: shapes and versioning only. Transport and auth land in Phase 4.
//! The auth token travels in the `Authorization` header of the WSS upgrade,
//! never inside a message.

#![cfg_attr(test, allow(clippy::unwrap_used))]

use music_core::{DeviceId, TrackId};
use serde::{Deserialize, Serialize};

/// Bump on any breaking change. The server rejects a `Hello` whose major differs.
pub const PROTOCOL_VERSION: u16 = 1;

/// Shared playback session. `revision` is assigned by the server; a client's
/// update carries the revision it was based on and loses if it is stale.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SessionState {
    pub active_device: Option<DeviceId>,
    pub current: Option<TrackId>,
    pub position_ms: u64,
    /// When `position_ms` was sampled on the active device, so others can
    /// extrapolate the live position.
    pub sampled_at_unix_ms: u64,
    pub playing: bool,
    pub queue: Vec<TrackId>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum RemoteCommand {
    Play,
    Pause,
    Next,
    Previous,
    Seek {
        position_ms: u64,
    },
    /// Hand playback to the target device at the current position.
    TransferHere,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClientMsg {
    Hello {
        protocol: u16,
        device: DeviceId,
        name: String,
        app_version: String,
    },
    UpdateState {
        base_revision: u64,
        state: SessionState,
    },
    Command {
        target: DeviceId,
        command: RemoteCommand,
    },
    Ping {
        nonce: u64,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerMsg {
    Welcome {
        protocol: u16,
        server_version: String,
    },
    State {
        revision: u64,
        state: SessionState,
    },
    Command {
        from: DeviceId,
        command: RemoteCommand,
    },
    /// Your update was based on an old revision; here is the current one.
    Conflict {
        revision: u64,
        state: SessionState,
    },
    Error {
        code: ErrorCode,
        message: String,
    },
    Pong {
        nonce: u64,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    ProtocolMismatch,
    Unauthorized,
    UnknownDevice,
    BadMessage,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wire_format_is_stable() {
        let m = ClientMsg::Command {
            target: DeviceId("mac".into()),
            command: RemoteCommand::Seek { position_ms: 5 },
        };
        let json = serde_json::to_string(&m).unwrap();
        assert_eq!(
            json,
            r#"{"type":"command","target":"mac","command":{"type":"seek","position_ms":5}}"#
        );
        assert_eq!(serde_json::from_str::<ClientMsg>(&json).unwrap(), m);
    }
}
