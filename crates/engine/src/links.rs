//! Links to songs looked up a short while ago.
//!
//! A lookup is the longest part of starting a song, and too many of them make YouTube
//! refuse to answer. A link works for some hours, so a song chosen again, or one that was
//! already looked up as the next one, uses the link there is. A link that stops working
//! earlier is replaced by the cache, which looks the song up again on a refusal.

use std::sync::Mutex;

use music_core::{AudioPreference, ResolvedStream, TrackId};

use crate::lock;

/// A link is used only if it lasts at least this much longer: a song's length and more.
const MARGIN_MS: u64 = 20 * 60 * 1000;
/// More songs than anyone goes back to in the hours a link lasts.
const MAX_LINKS: usize = 200;

#[derive(Default)]
pub(crate) struct Links(Mutex<Vec<(TrackId, AudioPreference, ResolvedStream)>>);

impl Links {
    pub(crate) fn get(&self, track: &TrackId, pref: &AudioPreference) -> Option<ResolvedStream> {
        let mut known = lock(&self.0);
        let now = crate::now_unix_ms();
        known.retain(|(_, _, s)| !s.is_stale(now, MARGIN_MS));
        let (_, _, s) = known.iter().find(|(t, p, _)| t == track && p == pref)?;
        Some(s.clone())
    }

    /// Keeps a link that says how long it lasts.
    pub(crate) fn put(&self, track: &TrackId, pref: &AudioPreference, stream: &ResolvedStream) {
        let mut known = lock(&self.0);
        known.retain(|(t, p, _)| t != track || p != pref);
        if stream.expires_at_unix_ms.is_none() {
            return;
        }
        if known.len() >= MAX_LINKS {
            known.remove(0);
        }
        known.push((track.clone(), pref.clone(), stream.clone()));
    }

    /// The links to `track` may be why it didn't play.
    pub(crate) fn forget(&self, track: &TrackId) {
        lock(&self.0).retain(|(t, ..)| t != track);
    }

    /// Links are made for the network they were asked for on.
    pub(crate) fn clear(&self) {
        lock(&self.0).clear();
    }
}
