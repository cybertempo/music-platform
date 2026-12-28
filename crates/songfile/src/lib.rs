//! The files of saved songs.
//!
//! * [`webm_to_opus`] moves YouTube's Opus audio from WebM into an Ogg `.opus` file.
//!   The compressed audio is copied packet by packet and never re-encoded, so nothing
//!   is lost. Android only lets an app put audio files in the shared Music folder, and
//!   it counts `.webm` as video; `.opus` also has room for tags.
//! * [`write_tags`] puts the song's info, cover, lyrics and credits inside the file, so
//!   every music player shows them and there are no loose files beside the songs.
//! * [`audio_digest`] fingerprints only the audio, to prove neither step changed it.
//! * [`file_name`] makes a readable name that every file system accepts.

#![cfg_attr(test, allow(clippy::unwrap_used))]

mod files;
mod name;
mod remux;
mod tags;

pub use files::rename_new;
pub use name::file_name;
pub use remux::{audio_digest, fingerprint, webm_to_opus};
pub use tags::{Cover, CreditTags, InfoTags, Tags, read_tags, write_tags};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("i/o: {0}")]
    Io(#[from] std::io::Error),
    /// Not a file this crate can work on. The caller keeps the original.
    #[error("unsupported audio file: {0}")]
    Unsupported(String),
    #[error("tags: {0}")]
    Tags(String),
}

pub type Result<T> = std::result::Result<T, Error>;
