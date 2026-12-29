//! # music-recommend
//!
//! Picks songs for the listener from what they told us (languages and artists in the
//! first-launch setup), what they play and what they want right now. No AI model and no network: the engine
//! fetches the candidates, this crate scores and mixes them, so every pick can be
//! tested and repeated.

#![cfg_attr(test, allow(clippy::unwrap_used))]

pub mod languages;
pub mod mix;
pub mod moment;
pub mod taste;
pub mod vocabulary;
pub mod weights;

pub use languages::{LANGUAGES, Language, language};
pub use mix::{Candidate, Signals, mix};
pub use moment::{Moment, closest};
pub use taste::{SetupStatus, Taste, popular_artists};
