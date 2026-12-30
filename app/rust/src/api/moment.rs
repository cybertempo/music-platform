//! Moment mode (`moment` in the UI contract): plays for what the listener wants right
//! now, from a few typed words or the songs they pick.

use music_engine::MomentKind;
use music_recommend::Moment;
use music_recommend::moment::EXAMPLES;

use super::commands::{on_engine, track_ids};
use super::dto::{BridgeError, TrackDto};
use super::engine::engine;

/// The moment that is on.
#[derive(Debug, Clone)]
pub struct MomentDto {
    /// What was typed. `None`: the moment follows `picks`.
    pub text: Option<String>,
    /// What the app understood from it, one label each.
    pub understood: Vec<String>,
    /// Nothing matched everything asked for, so the songs are only close.
    pub loose: bool,
    /// The songs the moment follows, oldest first.
    pub picks: Vec<TrackDto>,
}

#[flutter_rust_bridge::frb(sync)]
pub fn moment() -> Result<Option<MomentDto>, BridgeError> {
    Ok(engine()?.moment().map(|m| match m.kind {
        MomentKind::Words(w) => MomentDto {
            understood: w.understood(),
            text: Some(w.text),
            loose: m.loose,
            picks: vec![],
        },
        MomentKind::Songs(songs) => MomentDto {
            text: None,
            understood: vec![],
            loose: m.loose,
            picks: songs.iter().map(TrackDto::from).collect(),
        },
    }))
}

/// What a description would mean, one label each. Empty: nothing to go by.
#[flutter_rust_bridge::frb(sync)]
pub fn understand_moment(text: String) -> Vec<String> {
    Moment::understand(&text).map_or_else(Vec::new, |m| m.understood())
}

#[flutter_rust_bridge::frb(sync)]
pub fn moment_examples() -> Vec<String> {
    EXAMPLES.iter().map(|e| (*e).into()).collect()
}

/// Turns the mode on for a description and plays.
pub async fn start_moment_from_words(text: String) -> Result<(), BridgeError> {
    on_engine(move |e| async move { e.start_moment_from_words(&text).await }).await
}

/// Turns the mode on for picked songs; with none, the next song played is the first.
pub async fn start_moment_from_songs(track_ids: Vec<String>) -> Result<(), BridgeError> {
    let ids = self::track_ids(&track_ids)?;
    on_engine(move |e| async move { e.start_moment_from_songs(&ids).await }).await
}

#[flutter_rust_bridge::frb(sync)]
pub fn stop_moment() -> Result<(), BridgeError> {
    Ok(engine()?.stop_moment()?)
}
