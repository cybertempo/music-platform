//! # music-engine
//!
//! Owns state and coordination: plugin registry, event bus, queue, stream
//! resolution and the player command channel. Owns its own tokio runtime so the
//! FRB layer (and tests) never need one.
//!
//! Phase 1 is a skeleton: SQLite library, downloads and the chunking proxy land
//! in Phase 2/3 behind the same API.

#![cfg_attr(test, allow(clippy::unwrap_used))]

pub mod bus;
pub mod cadence;
mod media;
pub mod queue;
pub mod registry;
pub mod runtime;

use std::sync::{Arc, Mutex, MutexGuard};

use music_core::{
    AudioPreference, EngineEvent, Error, HostEnv, Origin, PlaybackState, PlayerCommand,
    PlayerErrorKind, PlayerEvent, QueueEntryId, Result, StreamLocation, Track, TrackId,
};
use tokio::sync::mpsc;

pub use bus::{EventBus, Subscription};
pub use media::HandleRole;
pub use queue::{
    Advance, EndBehaviour, EntryOrigin, LinkRule, Queue, QueueEntry, QueueSnapshot, Reason,
    RepeatMode, ShuffleMode, Trigger,
};
pub use registry::Registry;

/// Wall clock in unix ms. One place so tests can reason about it.
pub fn now_unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

struct PlayState {
    state: PlaybackState,
    position_ms: u64,
    /// Re-resolves attempted for the current entry after a Forbidden error.
    retries: u8,
}

struct Inner {
    env: HostEnv,
    registry: Arc<Registry>,
    media: media::Media,
    bus: EventBus,
    queue: Mutex<Queue>,
    play: Mutex<PlayState>,
    pref: Mutex<AudioPreference>,
    player_tx: mpsc::UnboundedSender<PlayerCommand>,
}

/// Cheap to clone; all clones share state.
#[derive(Clone)]
pub struct Engine {
    inner: Arc<Inner>,
}

/// Receives commands for the Dart player. Exactly one exists per engine.
pub struct PlayerCommands(pub mpsc::UnboundedReceiver<PlayerCommand>);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    // A panic while holding a lock must not take the whole app down with it.
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Engine {
    pub fn new(env: HostEnv, registry: Registry) -> (Self, PlayerCommands) {
        let (player_tx, rx) = mpsc::unbounded_channel();
        let engine = Self {
            inner: Arc::new(Inner {
                media: media::Media::new(env.cache_dir.clone()),
                env,
                registry: Arc::new(registry),
                bus: EventBus::new(1024),
                queue: Mutex::new(Queue::default()),
                play: Mutex::new(PlayState {
                    state: PlaybackState::Idle,
                    position_ms: 0,
                    retries: 0,
                }),
                pref: Mutex::new(AudioPreference::default()),
                player_tx,
            }),
        };
        let warm = engine.clone();
        runtime::spawn(async move { warm.inner.registry.warm_up_resolvers().await });
        (engine, PlayerCommands(rx))
    }

    pub fn env(&self) -> &HostEnv {
        &self.inner.env
    }
    pub fn registry(&self) -> &Registry {
        &self.inner.registry
    }
    pub fn subscribe(&self) -> Subscription {
        self.inner.bus.subscribe()
    }
    pub fn queue_snapshot(&self) -> QueueSnapshot {
        lock(&self.inner.queue).snapshot()
    }
    pub fn playback_state(&self) -> PlaybackState {
        lock(&self.inner.play).state
    }

    fn emit(&self, event: EngineEvent) {
        self.inner.bus.publish(Origin::Local, event);
    }
    fn send(&self, cmd: PlayerCommand) {
        // Receiver gone = app shutting down; nothing useful to do.
        let _ = self.inner.player_tx.send(cmd);
    }

    // ---- queue -------------------------------------------------------------

    pub fn enqueue(&self, tracks: Vec<Track>) -> Vec<QueueEntryId> {
        let (ids, rev) = {
            let mut q = lock(&self.inner.queue);
            let ids = q.append(tracks);
            (ids, q.revision())
        };
        self.emit(EngineEvent::QueueUpdated { revision: rev });
        ids
    }

    pub fn set_shuffle(&self, on: bool, seed: u64) {
        let rev = {
            let mut q = lock(&self.inner.queue);
            let mode = if on {
                ShuffleMode::Tracks
            } else {
                ShuffleMode::Off
            };
            // No expected revision: this internal call can't be stale.
            if let Err(e) = q.set_shuffle(None, mode, seed) {
                tracing::warn!(error = %e, "shuffle failed");
            }
            q.revision()
        };
        self.emit(EngineEvent::QueueUpdated { revision: rev });
    }

    // ---- playback ----------------------------------------------------------

    /// Resolve and load `entry`. Async because resolving can take seconds.
    pub async fn play_entry(&self, entry: QueueEntryId, start_ms: u64) -> Result<()> {
        let track = {
            let mut q = lock(&self.inner.queue);
            q.set_current(entry)?;
            q.current()
                .map(|e| e.track.clone())
                .ok_or_else(|| Error::not_found("entry"))?
        };
        {
            let mut p = lock(&self.inner.play);
            p.state = PlaybackState::Loading;
            p.position_ms = start_ms;
            p.retries = 0;
        }
        self.emit(EngineEvent::TrackChanged {
            track: Some(track.id.clone()),
        });
        let location = self.locate(&track.id, HandleRole::Current).await?;
        self.send(PlayerCommand::Load {
            entry,
            location,
            start_ms,
            autoplay: true,
        });
        Ok(())
    }

    /// Resolves `id`. Chunked streams go through the shared cache and the local proxy,
    /// so playback and Save share one transfer; others are played directly.
    async fn locate(&self, id: &TrackId, role: HandleRole) -> Result<StreamLocation> {
        let pref = lock(&self.inner.pref).clone();
        let stream = self.inner.registry.resolve(id, &pref).await?;
        if !media::Media::wants(&stream) {
            return Ok(StreamLocation::Remote { stream });
        }
        let asset = self
            .inner
            .media
            .asset(
                Arc::downgrade(&self.inner.registry),
                id,
                &pref,
                stream.clone(),
            )
            .await?;
        let url = self.inner.media.serve(role, asset).await?;
        Ok(StreamLocation::Proxied { url, stream })
    }

    /// Saves `id` for offline use and returns the published file. Shares the transfer
    /// with playback when the track is playing. The save keeps running in the background
    /// if the caller stops waiting or playback moves on.
    pub async fn save(&self, id: &TrackId) -> Result<std::path::PathBuf> {
        let pref = lock(&self.inner.pref).clone();
        let stream = self.inner.registry.resolve(id, &pref).await?;
        if !media::Media::wants(&stream) {
            return Err(Error::unsupported("saving a stream of unknown length"));
        }
        let asset = self
            .inner
            .media
            .asset(Arc::downgrade(&self.inner.registry), id, &pref, stream)
            .await?;
        tokio::spawn(async move { asset.save().await })
            .await
            .map_err(|e| Error::internal(e.to_string()))?
            .map_err(media::cache_error)
    }

    pub fn pause(&self) {
        self.send(PlayerCommand::Pause);
    }
    pub fn resume(&self) {
        self.send(PlayerCommand::Play);
    }
    pub fn seek(&self, position_ms: u64) {
        self.send(PlayerCommand::Seek { position_ms });
    }

    pub async fn next(&self) -> Result<()> {
        let step = lock(&self.inner.queue).advance(Trigger::Skip);
        self.follow(step).await
    }

    /// Acts on the queue planner's decision.
    async fn follow(&self, step: Advance) -> Result<()> {
        let rev = lock(&self.inner.queue).revision();
        self.emit(EngineEvent::QueueUpdated { revision: rev });
        match step {
            Advance::Play(e) => self.play_entry(e, 0).await,
            Advance::RestorePrevious {
                entry: Some(e),
                position_ms,
            } => self.play_entry(e, position_ms).await,
            // Radio and fallback loading arrive with the recommender and library (M1/M3);
            // until then the queue simply ends.
            Advance::NeedRadio
            | Advance::NeedFallback(_)
            | Advance::RestorePrevious { entry: None, .. }
            | Advance::Stop => {
                self.send(PlayerCommand::Stop);
                self.inner.media.release(HandleRole::Current);
                self.emit(EngineEvent::TrackChanged { track: None });
                Ok(())
            }
        }
    }

    /// Feed every event from the Dart player in here.
    pub async fn on_player_event(&self, ev: PlayerEvent) -> Result<()> {
        let current = lock(&self.inner.queue).current().map(|e| e.id);
        match ev {
            PlayerEvent::State { entry, state } => {
                if entry.is_some() && entry != current {
                    return Ok(()); // late event from a previous track
                }
                lock(&self.inner.play).state = state;
                self.emit(EngineEvent::PlaybackStateChanged { state });
            }
            PlayerEvent::Position {
                entry, position_ms, ..
            } if Some(entry) == current => {
                lock(&self.inner.play).position_ms = position_ms;
            }
            PlayerEvent::AdvancedTo { entry } => {
                let track = {
                    let mut q = lock(&self.inner.queue);
                    q.set_current(entry)?;
                    q.current().map(|e| e.track.id.clone())
                };
                self.emit(EngineEvent::TrackChanged { track });
            }
            PlayerEvent::Ended { entry } if Some(entry) == current => {
                let step = lock(&self.inner.queue).advance(Trigger::Ended);
                self.follow(step).await?
            }
            PlayerEvent::Error {
                entry: Some(entry),
                kind: PlayerErrorKind::Forbidden,
                ..
            } if Some(entry) == current => {
                // Expired or rejected URL: re-resolve once, resume where we were.
                let (retry, pos) = {
                    let mut p = lock(&self.inner.play);
                    p.retries += 1;
                    (p.retries <= 1, p.position_ms)
                };
                if retry {
                    let track = lock(&self.inner.queue)
                        .current()
                        .map(|e| e.track.id.clone());
                    if let Some(t) = track {
                        let location = self.locate(&t, HandleRole::Current).await?;
                        self.send(PlayerCommand::Load {
                            entry,
                            location,
                            start_ms: pos,
                            autoplay: true,
                        });
                    }
                } else {
                    self.emit(EngineEvent::Warning {
                        message: "stream rejected twice; skipping".into(),
                    });
                    self.next().await?;
                }
            }
            PlayerEvent::Error { message, .. } => {
                tracing::warn!(%message, "player error");
                self.emit(EngineEvent::Warning { message });
            }
            _ => {}
        }
        Ok(())
    }
}
