//! The UI's catalogue and transport commands: search across sources, find a track
//! by ID, play a list of tracks, go back.
//!
//! Search results are written to the library's track table, so a later "play this"
//! only needs the ID: the UI never sends whole track records back.

use std::time::Duration;

use music_core::{
    Error, Page, PlaybackState, Result, SearchItem, SearchQuery, SourceId, Track, TrackId,
};

use crate::{Engine, lock};

/// A slow source must not hold up the others' results.
pub const SEARCH_TIMEOUT: Duration = Duration::from_secs(15);

/// "Previous" restarts the song instead when it has played longer than this.
pub const RESTART_THRESHOLD_MS: u64 = 3_000;

/// One source's answer to a search.
#[derive(Debug, Clone)]
pub struct SourceResults {
    pub source: SourceId,
    pub result: std::result::Result<Page<SearchItem>, Error>,
}

impl Engine {
    /// Searches every source that can, at the same time. Each source answers on its
    /// own, so one failing (offline, bot-checked) still shows the others' results.
    /// With `only`, asks just that source (used for "load more").
    pub async fn search(&self, query: &SearchQuery, only: Option<&SourceId>) -> Vec<SourceResults> {
        let sources: Vec<_> = self
            .inner
            .registry
            .sources()
            .filter(|s| s.capabilities().search)
            .filter(|s| only.is_none_or(|id| s.id() == id))
            .cloned()
            .collect();
        let mut set = tokio::task::JoinSet::new();
        for (i, s) in sources.into_iter().enumerate() {
            let query = query.clone();
            set.spawn(async move {
                let result = match tokio::time::timeout(SEARCH_TIMEOUT, s.search(&query)).await {
                    Ok(r) => r,
                    Err(_) => Err(Error::Network {
                        message: format!("{} took too long to answer", s.display_name()),
                    }),
                };
                (
                    i,
                    SourceResults {
                        source: s.id().clone(),
                        result,
                    },
                )
            });
        }
        let mut done = Vec::new();
        while let Some(joined) = set.join_next().await {
            match joined {
                Ok(r) => done.push(r),
                Err(e) => tracing::warn!(error = %e, "a search task failed"),
            }
        }
        // Keep the registry's (stable) order, so results don't jump around.
        done.sort_by_key(|(i, _)| *i);
        let results: Vec<SourceResults> = done.into_iter().map(|(_, r)| r).collect();
        let tracks: Vec<Track> = results
            .iter()
            .filter_map(|r| r.result.as_ref().ok())
            .flat_map(|p| p.items.iter())
            .filter_map(|i| match i {
                SearchItem::Track(t) => Some(t.clone()),
                _ => None,
            })
            .collect();
        self.remember(&tracks);
        results
    }

    /// Stores tracks so they can be played or shown by ID later.
    pub fn remember(&self, tracks: &[Track]) {
        if tracks.is_empty() {
            return;
        }
        if let Err(e) = self.inner.library.upsert_tracks(tracks) {
            tracing::warn!(error = %e, "couldn't store track details");
        }
    }

    /// A track's details: from the library if known, otherwise from its source.
    pub async fn track(&self, id: &TrackId) -> Result<Track> {
        if let Some(t) = self.inner.library.track(id)? {
            return Ok(t);
        }
        let src = self
            .inner
            .registry
            .source(id.source())
            .ok_or_else(|| Error::NotFound {
                what: format!("source {}", id.source()),
            })?
            .clone();
        let t = src.track(id).await?;
        self.remember(std::slice::from_ref(&t));
        Ok(t)
    }

    /// Replaces the queue with `ids` and plays the one at `start`. Tracks that can't
    /// be found are left out; it fails only if none can.
    pub async fn play_tracks(&self, ids: &[TrackId], start: usize) -> Result<()> {
        if ids.is_empty() {
            return Err(Error::invalid("nothing to play"));
        }
        let start_id = ids.get(start).unwrap_or(&ids[0]).clone();
        let mut tracks = Vec::with_capacity(ids.len());
        for id in ids {
            match self.track(id).await {
                Ok(t) => tracks.push(t),
                Err(e) => tracing::warn!(track = %id, error = %e, "left out of the queue"),
            }
        }
        if tracks.is_empty() {
            return Err(Error::NotFound {
                what: "any of these tracks".into(),
            });
        }
        let entries = self.edit_queue(|q| {
            q.clear(None)?;
            Ok(q.append(tracks.clone()))
        })?;
        let first = tracks
            .iter()
            .position(|t| t.id == start_id)
            .and_then(|i| entries.get(i))
            .or(entries.first())
            .copied()
            .ok_or_else(|| Error::internal("queue is empty after adding tracks"))?;
        self.play_entry(first, 0).await
    }

    /// Restarts the song after a few seconds of play, otherwise goes to the previous
    /// entry (or restarts when there is none).
    pub async fn previous(&self) -> Result<()> {
        let (state, position) = {
            let p = lock(&self.inner.play);
            (p.state, p.position_ms)
        };
        let prev = lock(&self.inner.queue).peek_previous();
        match prev {
            Some(e) if position <= RESTART_THRESHOLD_MS || state == PlaybackState::Idle => {
                self.play_entry(e, 0).await
            }
            _ => {
                self.seek(0);
                Ok(())
            }
        }
    }
}
