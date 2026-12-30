//! Bridge-facing types. Kept flat and FRB-friendly; mapped to/from music-core
//! here so core never depends on FRB and Dart never sees internal types.

use music_core as core;

#[derive(Debug, Clone, Copy)]
pub enum OsDto {
    Android,
    MacOs,
    Linux,
    Windows,
}

#[derive(Debug, Clone)]
pub struct EngineConfig {
    pub os: OsDto,
    pub device_id: String,
    pub device_name: String,
    pub data_dir: String,
    pub cache_dir: String,
    pub music_root: String,
    pub library_dirs: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct BridgeError {
    /// Stable machine-readable kind, e.g. `offline`, `extractor_outdated`.
    pub kind: String,
    pub message: String,
    pub retryable: bool,
}

impl From<core::Error> for BridgeError {
    fn from(e: core::Error) -> Self {
        let kind = match &e {
            core::Error::Network { .. } => "network",
            core::Error::Offline => "offline",
            core::Error::RateLimited { .. } => "rate_limited",
            core::Error::NotFound { .. } => "not_found",
            core::Error::Unavailable { .. } => "unavailable",
            core::Error::AuthRequired => "auth_required",
            core::Error::Cancelled => "cancelled",
            core::Error::Unsupported { .. } => "unsupported",
            core::Error::ExtractorOutdated { .. } => "extractor_outdated",
            core::Error::Io { .. } => "io",
            core::Error::Invalid { .. } => "invalid",
            core::Error::Internal { .. } => "internal",
            core::Error::StaleRevision { .. } => "stale_revision",
            core::Error::CycleRejected => "cycle_rejected",
            core::Error::BlockedByProvider { .. } => "blocked_by_provider",
            core::Error::NeedsWifi => "needs_wifi",
        };
        Self {
            kind: kind.into(),
            retryable: e.is_retryable(),
            message: e.to_string(),
        }
    }
}

/// A blocked song, as kept in the library.
#[derive(Debug, Clone)]
pub struct TrackBlockDto {
    pub block_id: i64,
    pub track_id: String,
    /// Milliseconds since 1970.
    pub created_at: i64,
}

#[derive(Debug, Clone)]
pub struct TrackDto {
    pub id: String,
    pub title: String,
    /// "Artist A, Artist B", for one-line display.
    pub artist: String,
    pub artists: Vec<ArtistRefDto>,
    pub album: Option<String>,
    pub album_id: Option<String>,
    pub duration_ms: Option<u64>,
    /// `https://` or `file://`.
    pub artwork_url: Option<String>,
    /// The catalogue it came from, e.g. `ytmusic`, `local`.
    pub source: String,
}

#[derive(Debug, Clone)]
pub struct ArtistRefDto {
    pub id: Option<String>,
    pub name: String,
}

impl From<&core::Track> for TrackDto {
    fn from(t: &core::Track) -> Self {
        Self {
            id: t.id.to_string(),
            title: t.title.clone(),
            artist: t.artist_line(),
            artists: t
                .artists
                .iter()
                .map(|a| ArtistRefDto {
                    id: a.id.as_ref().map(|i| i.to_string()),
                    name: a.name.clone(),
                })
                .collect(),
            album: t.album.as_ref().map(|a| a.title.clone()),
            album_id: t
                .album
                .as_ref()
                .and_then(|a| a.id.as_ref())
                .map(|i| i.to_string()),
            duration_ms: t.duration_ms,
            artwork_url: music_core::artwork::cover_url(&t.artwork),
            source: t.id.source().to_string(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct QueueEntryDto {
    pub entry_id: u64,
    pub track: TrackDto,
    pub origin: EntryOriginDto,
    pub pinned: bool,
}

#[derive(Debug, Clone, Copy)]
pub enum EntryOriginDto {
    Manual,
    Radio,
    Linked,
    Fallback,
}

#[derive(Debug, Clone)]
pub struct QueueDto {
    pub revision: u64,
    pub entries: Vec<QueueEntryDto>,
    pub current: Option<u64>,
    pub shuffled: bool,
    pub repeat: super::commands::RepeatDto,
    pub end: super::commands::EndBehaviourDto,
    /// Playing a temporary queue; the previous one comes back afterwards.
    pub temporary: bool,
    /// Where the queue stops or loops, if anywhere.
    pub point: Option<super::playlists::QueuePointDto>,
    /// Playlists that play after the queue, in order.
    pub linked: Vec<super::playlists::LinkedPlaylistDto>,
}

/// Where the player should read from. `headers` only apply to `url`.
#[derive(Debug, Clone)]
pub struct MediaSourceDto {
    pub url: String,
    pub headers: Vec<(String, String)>,
}

impl From<core::StreamLocation> for MediaSourceDto {
    fn from(l: core::StreamLocation) -> Self {
        match l {
            core::StreamLocation::File { path } => Self {
                url: path.to_string_lossy().into_owned(),
                headers: vec![],
            },
            core::StreamLocation::Remote { stream } => Self {
                url: stream.url,
                headers: stream.headers,
            },
            core::StreamLocation::Proxied { url, .. } => Self {
                url,
                headers: vec![],
            },
        }
    }
}

#[derive(Debug, Clone)]
pub enum PlayerCommandDto {
    Load {
        load: u32,
        entry_id: u64,
        source: MediaSourceDto,
        start_ms: u64,
        autoplay: bool,
    },
    Preload {
        entry_id: u64,
        source: MediaSourceDto,
    },
    ClearPreload,
    Play,
    Pause,
    Seek {
        position_ms: u64,
    },
    Stop,
    SetVolume {
        volume: f32,
    },
    SetFilters {
        af: String,
    },
    FilterCommand {
        label: String,
        param: String,
        value: String,
    },
}

impl From<core::PlayerCommand> for PlayerCommandDto {
    fn from(c: core::PlayerCommand) -> Self {
        use core::PlayerCommand as C;
        match c {
            C::Load {
                load,
                entry,
                location,
                start_ms,
                autoplay,
            } => Self::Load {
                load,
                entry_id: entry.0,
                source: location.into(),
                start_ms,
                autoplay,
            },
            C::Preload { entry, location } => Self::Preload {
                entry_id: entry.0,
                source: location.into(),
            },
            C::ClearPreload => Self::ClearPreload,
            C::Play => Self::Play,
            C::Pause => Self::Pause,
            C::Seek { position_ms } => Self::Seek { position_ms },
            C::Stop => Self::Stop,
            C::SetVolume { volume } => Self::SetVolume { volume },
            C::SetFilters { af } => Self::SetFilters { af },
            C::FilterCommand {
                label,
                param,
                value,
            } => Self::FilterCommand {
                label,
                param,
                value,
            },
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub enum PlaybackStateDto {
    Idle,
    Loading,
    Buffering,
    Playing,
    Paused,
    Ended,
    Error,
}

impl From<PlaybackStateDto> for core::PlaybackState {
    fn from(s: PlaybackStateDto) -> Self {
        use PlaybackStateDto as D;
        match s {
            D::Idle => Self::Idle,
            D::Loading => Self::Loading,
            D::Buffering => Self::Buffering,
            D::Playing => Self::Playing,
            D::Paused => Self::Paused,
            D::Ended => Self::Ended,
            D::Error => Self::Error,
        }
    }
}

impl From<core::PlaybackState> for PlaybackStateDto {
    fn from(s: core::PlaybackState) -> Self {
        use core::PlaybackState as S;
        match s {
            S::Idle => Self::Idle,
            S::Loading => Self::Loading,
            S::Buffering => Self::Buffering,
            S::Playing => Self::Playing,
            S::Paused => Self::Paused,
            S::Ended => Self::Ended,
            S::Error => Self::Error,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub enum PlayerErrorKindDto {
    Forbidden,
    Network,
    Decode,
    Other,
}

#[derive(Debug, Clone)]
pub enum PlayerEventDto {
    State {
        entry_id: Option<u64>,
        state: PlaybackStateDto,
    },
    Position {
        entry_id: u64,
        position_ms: u64,
        sampled_at_unix_ms: u64,
    },
    Duration {
        entry_id: u64,
        duration_ms: u64,
    },
    AdvancedTo {
        entry_id: u64,
    },
    Ended {
        entry_id: u64,
    },
    Error {
        entry_id: Option<u64>,
        kind: PlayerErrorKindDto,
        message: String,
    },
}

impl From<PlayerEventDto> for core::PlayerEvent {
    fn from(e: PlayerEventDto) -> Self {
        use PlayerEventDto as D;
        use core::QueueEntryId as Q;
        match e {
            D::State { entry_id, state } => Self::State {
                entry: entry_id.map(Q),
                state: state.into(),
            },
            D::Position {
                entry_id,
                position_ms,
                sampled_at_unix_ms,
            } => Self::Position {
                entry: Q(entry_id),
                position_ms,
                sampled_at_unix_ms,
            },
            D::Duration {
                entry_id,
                duration_ms,
            } => Self::Duration {
                entry: Q(entry_id),
                duration_ms,
            },
            D::AdvancedTo { entry_id } => Self::AdvancedTo { entry: Q(entry_id) },
            D::Ended { entry_id } => Self::Ended { entry: Q(entry_id) },
            D::Error {
                entry_id,
                kind,
                message,
            } => Self::Error {
                entry: entry_id.map(Q),
                kind: match kind {
                    PlayerErrorKindDto::Forbidden => core::PlayerErrorKind::Forbidden,
                    PlayerErrorKindDto::Network => core::PlayerErrorKind::Network,
                    PlayerErrorKindDto::Decode => core::PlayerErrorKind::Decode,
                    PlayerErrorKindDto::Other => core::PlayerErrorKind::Other,
                },
                message,
            },
        }
    }
}

/// Engine events for the UI. Coarse on purpose: the UI re-fetches snapshots.
#[derive(Debug, Clone)]
pub enum EngineEventDto {
    TrackChanged {
        seq: u64,
        track_id: Option<String>,
    },
    QueueUpdated {
        seq: u64,
        revision: u64,
    },
    PlaybackStateChanged {
        seq: u64,
        state: PlaybackStateDto,
    },
    Warning {
        seq: u64,
        message: String,
    },
    /// The current track couldn't be played; playback is in `Error`.
    PlaybackFailed {
        seq: u64,
        track_id: String,
        error: BridgeError,
    },
    /// A song that couldn't be played was passed over; the next one plays.
    SongSkipped {
        seq: u64,
        track_id: String,
        error: BridgeError,
    },
    /// Something else changed; the UI may refresh what it shows.
    Other {
        seq: u64,
    },
    /// The UI fell behind and missed events: re-fetch every snapshot.
    Lagged {
        missed: u64,
    },
}

impl From<core::EventEnvelope> for EngineEventDto {
    fn from(e: core::EventEnvelope) -> Self {
        use core::EngineEvent as E;
        let seq = e.seq;
        match e.event {
            E::TrackChanged { track } => Self::TrackChanged {
                seq,
                track_id: track.map(|t| t.to_string()),
            },
            E::QueueUpdated { revision } => Self::QueueUpdated { seq, revision },
            E::PlaybackStateChanged { state } => Self::PlaybackStateChanged {
                seq,
                state: state.into(),
            },
            E::Warning { message } => Self::Warning { seq, message },
            E::PlaybackFailed { track, error } => Self::PlaybackFailed {
                seq,
                track_id: track.to_string(),
                error: error.into(),
            },
            E::SongSkipped { track, error } => Self::SongSkipped {
                seq,
                track_id: track.to_string(),
                error: error.into(),
            },
            _ => Self::Other { seq },
        }
    }
}
