//! Shared chunk cache and local proxy.
//!
//! One transfer serves both playback and Save: the player reads through the local
//! [`Proxy`], which fills an [`Asset`]'s chunks on demand (a seek fetches its chunk
//! first), and [`Asset::save`] fills the remaining gaps, verifies and publishes the file.
//!
//! Rules (design v2.1, "Shared cache" and "Byte identity"):
//! - progress (which chunks are done) is saved to disk, so a killed transfer resumes;
//! - concurrent reads of the same chunk share one request, and the player gets a chunk's
//!   bytes as they arrive;
//! - an expired link is refreshed once; the refreshed source must have the same identity
//!   (source key, content length) and the same first-chunk digest, otherwise the partial
//!   file restarts; a second denial stops;
//! - only a complete, verified file is published, by atomic rename;
//! - the proxy serves only registered, revocable handles on 127.0.0.1, never URLs.
#![cfg_attr(test, allow(clippy::unwrap_used))]

mod asset;
mod complete;
mod fetch;
mod live;
mod open_files;
mod proxy;
mod prune;

pub use asset::{Asset, AssetConfig, CacheError, Progress, file_sha256};
pub use complete::complete_copy;
pub use fetch::{
    AssetIdentity, ChunkFetcher, FetchError, HttpFetcher, RangeMode, Source, http_client,
};
pub use proxy::{Handle, Proxy, ProxyError};
pub use prune::{PruneReport, discard, prune, touch};
