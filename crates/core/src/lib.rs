//! # music-core
//!
//! Shared models and plugin contracts for the music platform. This crate is the
//! one place every other crate agrees on, so it has hard rules:
//!
//! * **No I/O, no async runtime, no platform code, no FRB.** Everything here is
//!   plain data plus traits. Platform differences arrive through [`HostEnv`].
//! * **Plugins are compiled in, not loaded.** A plugin is a crate that implements
//!   one or more traits below and is registered at start, if its [`Feature`] is on.
//! * **Nothing panics across the bridge.** Every fallible call returns
//!   [`Result`] with a typed [`Error`].
//!
//! ## Edge cases the contracts encode
//!
//! | Concern | Where it is handled |
//! |---|---|
//! | Same song from YouTube, a download and a local file | Three distinct [`TrackId`]s; linked by `isrc` or a match table in the engine, never merged |
//! | Stream URLs expire (YouTube ≈ 6 h) | [`ResolvedStream::expires_at_unix_ms`]; never persisted; [`PlayerErrorKind::Forbidden`] triggers one re-resolve |
//! | Unchunked YouTube fetches are throttled (~41 KB/s measured) | [`FetchStrategy`] tells the fetcher how to chunk |
//! | Extractors break when YouTube changes | [`StreamResolver`] is separate from [`MusicSource`]; [`Error::ExtractorOutdated`] + [`StreamResolver::update`] |
//! | Same track twice in the queue | Queue entries have their own [`QueueEntryId`] |
//! | Large result sets | Every list call returns a [`Page`] with an opaque [`Continuation`] |
//! | Sync echo loops / missed events | [`EventEnvelope`] carries `seq` and [`Origin`] |
//! | Cancellation | All async trait methods must be cancel-safe on drop |
//! | Half/double tempo for running | `bpm` is stored raw; matching lives in the engine |

#![cfg_attr(test, allow(clippy::unwrap_used))]

pub mod artwork;
pub mod error;
pub mod event;
pub mod feature;
pub mod filter;
pub mod host;
pub mod ids;
pub mod model;
pub mod player;
pub mod playlist;
pub mod source;
pub mod stream;

pub use error::{Error, Result, UnavailableReason};
pub use event::{EngineEvent, EventEnvelope, Origin};
pub use feature::{Feature, Features};
pub use filter::{AudioFilter, FilterContext, FilterSegment, compose_af};
pub use host::{HostEnv, Os};
pub use ids::{AlbumId, ArtistId, DeviceId, PlaylistId, QueueEntryId, SourceId, TrackId};
pub use model::*;
pub use player::{PlaybackState, PlayerCommand, PlayerErrorKind, PlayerEvent, PlayerReport};
pub use playlist::{PlaylistEntry, PlaylistProvider, TrackQuery};
pub use source::{MusicSource, SourceCapabilities};
pub use stream::{
    AudioCodec, AudioPreference, Container, FetchStrategy, NetworkHint, ResolvedStream,
    StreamLocation, StreamResolver,
};
