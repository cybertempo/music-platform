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
mod commands;
mod data_saver;
pub mod downloads;
mod media;
pub mod moment;
mod playlists;
pub mod queue;
pub mod registry;
pub mod runtime;
mod sleep;
mod taste;

use std::sync::{Arc, Mutex, MutexGuard};

use music_core::{
    AudioFilter, AudioPreference, Availability, Continuation, EngineEvent, Error, Feature,
    FilterContext, HostEnv, Origin, PlaybackState, PlayerCommand, PlayerErrorKind, PlayerEvent,
    PlaylistEntry, PlaylistId, QueueEntryId, Result, StreamLocation, Track, TrackId, compose_af,
};
use tokio::sync::mpsc;

pub use bus::{EventBus, Subscription};
pub use commands::{
    BROWSE_TIMEOUT, HomeView, MAX_COLLECTION_TRACKS, PERSONAL_SHELF_LEN, PlaylistView,
    RESTART_THRESHOLD_MS, SEARCH_TIMEOUT, SourceResults,
};
pub use data_saver::{DataSaver, DataSaverMode, LATE_PRELOAD_MS, SAVER_MAX_KBPS};
pub use downloads::{DownloadsStatus, MoveProgress, SongInfo};
pub use media::HandleRole;
pub use moment::{ActiveMoment, MomentKind};
pub use music_library::{ExtraKind, ExtraState, Library};
pub use music_songfile::CreditTags;
pub use playlists::{LibraryEntry, LibraryPlaylistView};
pub use queue::{
    Advance, EndBehaviour, EntryOrigin, LinkRule, LinkedPlaylist, MAX_LINKED_PLAYLISTS, Queue,
    QueueEntry, QueuePoint, QueueSnapshot, Reason, RepeatMode, ShuffleMode, Trigger,
};
pub use registry::Registry;
pub use sleep::{MAX_SLEEP, MAX_SLEEP_SONGS, SleepAfter, SleepTimer, SleepView};
pub use taste::{MAX_SUGGESTED_ARTISTS, MIX_LEN};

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
    /// The current play has been written to the listening history.
    listened: bool,
    /// Playback intent. Every selection, skip, stop and removal bumps it; slow work
    /// for an older intent is dropped at the commit point instead of reaching the
    /// player or replacing the live proxy handle.
    generation: u64,
    /// Where the restored session left off; the first Play starts there.
    resume_at: Option<u64>,
    /// The current entry has played to its end, and what follows it still has to be loaded
    /// (a linked playlist, radio, the fallback). Play goes on there, not with the entry.
    finished: Option<QueueEntryId>,
    /// A Load reached the player and no Stop followed. Play with nothing loaded
    /// (after start-up or a stop) loads the current entry instead. The player's own
    /// state can't tell: it reports states with no entry while empty.
    loaded: bool,
    /// The listener wants sound: set by a selection or Play, cleared by Pause.
    /// A song that finishes loading starts only if this still holds, so Pause
    /// during a slow lookup (from the lock screen or a headset) isn't lost.
    wants_playing: bool,
    /// Position at the last session save, so saves happen every few seconds of
    /// play rather than on every position tick.
    saved_position_ms: u64,
}

/// A resolved stream, not yet handed to the player.
/// Library setting holding the stream cache limit in bytes.
const CACHE_LIMIT_KEY: &str = "cache.limit_bytes";

#[derive(Clone)]
enum Prepared {
    /// A saved copy on this device: plays with no network at all.
    Saved(std::path::PathBuf),
    Remote(music_core::ResolvedStream),
    Cached(Arc<music_cache::Asset>, music_core::ResolvedStream),
}

/// Radio is topped up when fewer entries than this are left after the current one,
/// so the next radio track can be preloaded for a gapless handoff.
const RADIO_LOW_WATER: usize = 2;
/// Upper bound on a fallback or linked playlist loaded into the queue.
const FALLBACK_MAX_TRACKS: usize = 500;
/// Version of the plain-radio rule, shown with each radio entry's reason.
const RADIO_ALGORITHM_VERSION: u32 = 1;

/// Where radio continues from.
#[derive(Default)]
struct RadioCursor {
    seed: Option<TrackId>,
    next: Option<Continuation>,
}

/// The entry preloaded in the player for a gapless handoff.
#[derive(Default)]
struct Preload {
    entry: Option<QueueEntryId>,
    /// Bumped on every change, so a slow resolve for an old choice is dropped.
    generation: u64,
    /// The stream already looked up for `entry`. Playing that entry reuses it, so a
    /// player that can't hand over gaplessly still skips a second lookup (audit M6).
    ready: Option<Prepared>,
}

struct Inner {
    env: HostEnv,
    registry: Arc<Registry>,
    library: Arc<Library>,
    /// Why the library on disk couldn't be opened, if it couldn't (audit M12).
    library_problem: Mutex<Option<String>>,
    media: media::Media,
    bus: EventBus,
    queue: Mutex<Queue>,
    play: Mutex<PlayState>,
    pref: Mutex<AudioPreference>,
    player_tx: mpsc::UnboundedSender<PlayerCommand>,
    /// Held while checking the generation, swapping the Current handle and sending
    /// Load, so two commits can never interleave.
    commit: tokio::sync::Mutex<()>,
    preload: Mutex<Preload>,
    /// Serialises preload resolves so an older one can't take the handle last.
    preload_turn: tokio::sync::Mutex<()>,
    /// Held while radio is fetched, so a top-up and an end-of-queue fetch never
    /// add the same page twice.
    radio: tokio::sync::Mutex<RadioCursor>,
    /// Held while the taste settings are read, changed and written back.
    taste: Mutex<()>,
    moment: moment::Runtime,
    data_saver: data_saver::Runtime,
    downloads: downloads::Runtime,
    sleep: sleep::Runtime,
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
    /// Opens the library at `data_dir/library.db`. If it can't be opened (for example
    /// a newer app wrote it), the engine runs on an empty in-memory library and warns,
    /// rather than touching the file.
    pub fn new(env: HostEnv, registry: Registry) -> (Self, PlayerCommands) {
        let path = env.data_dir.join("library.db");
        let (library, problem) = match Library::open(&path, &env.device_id.0) {
            Ok(l) => (l, None),
            Err(e) => {
                tracing::error!(error = %e, "library unavailable");
                let fallback = Library::open_in_memory(&env.device_id.0)
                    .or_else(|_| Library::open_in_memory("device"))
                    .expect("in-memory SQLite always opens");
                (fallback, Some(e))
            }
        };
        let (engine, cmds) = Self::with_library(env, registry, library);
        if engine.has(Feature::ResumeQueue) {
            engine.restore_session();
        }
        engine.settle_moment();
        engine.purge_playlists();
        if let Ok(Some(limit)) = engine.inner.library.setting::<u64>(CACHE_LIMIT_KEY) {
            engine.inner.media.set_limit(limit);
        }
        // Songs played in earlier runs may have left the cache over its limit.
        engine.inner.media.prune_soon();
        if let Some(e) = problem {
            *lock(&engine.inner.library_problem) = Some(e.to_string());
            engine.emit(EngineEvent::Warning {
                message: format!("Your library couldn't be opened, so changes won't be kept: {e}"),
            });
        }
        (engine, cmds)
    }

    /// Like [`Engine::new`] with a library the caller opened (tests, other profiles).
    pub fn with_library(
        env: HostEnv,
        registry: Registry,
        library: Library,
    ) -> (Self, PlayerCommands) {
        let (player_tx, rx) = mpsc::unbounded_channel();
        let engine = Self {
            inner: Arc::new(Inner {
                media: media::Media::new(env.cache_dir.clone()),
                env,
                registry: Arc::new(registry),
                library: Arc::new(library),
                library_problem: Mutex::new(None),
                bus: EventBus::new(1024),
                queue: Mutex::new(Queue::default()),
                play: Mutex::new(PlayState {
                    state: PlaybackState::Idle,
                    position_ms: 0,
                    retries: 0,
                    listened: false,
                    generation: 0,
                    resume_at: None,
                    finished: None,
                    saved_position_ms: 0,
                    loaded: false,
                    wants_playing: false,
                }),
                pref: Mutex::new(AudioPreference::default()),
                player_tx,
                commit: tokio::sync::Mutex::new(()),
                preload: Mutex::new(Preload::default()),
                preload_turn: tokio::sync::Mutex::new(()),
                radio: tokio::sync::Mutex::new(RadioCursor::default()),
                taste: Mutex::new(()),
                moment: Default::default(),
                data_saver: Default::default(),
                downloads: Default::default(),
                sleep: Default::default(),
            }),
        };
        engine.load_data_saver();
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
    /// Whether this build includes `f`.
    pub fn has(&self, f: Feature) -> bool {
        self.inner.registry.has(f)
    }
    pub fn library(&self) -> &Library {
        &self.inner.library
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

    /// Replaces the player's filter chain. It stays in place across songs.
    pub fn set_filters(&self, filters: &[&dyn AudioFilter]) -> Result<()> {
        let af = compose_af(filters, &FilterContext::default())?;
        self.send(PlayerCommand::SetFilters { af });
        Ok(())
    }

    // ---- queue -------------------------------------------------------------

    pub fn enqueue(&self, tracks: Vec<Track>) -> Vec<QueueEntryId> {
        self.edit_queue(|q| Ok(q.append(tracks)))
            .unwrap_or_default()
    }

    /// Applies a queue command (the UI contract's queue commands map one to one onto
    /// [`Queue`] methods), announces the new revision, then keeps radio topped up and
    /// the gapless preload in step with the new order.
    ///
    /// If the edit moves the current entry while something is playing (the playing
    /// entry was removed, the queue was cleared or replaced), playback follows it: the
    /// new current entry loads, or playback stops when there is none. Edits that leave
    /// the current entry alone never restart playback.
    pub fn edit_queue<T>(&self, edit: impl FnOnce(&mut Queue) -> Result<T>) -> Result<T> {
        self.end_old_moment();
        self.mark_new_entries();
        let (out, rev, before, after) = {
            let mut q = lock(&self.inner.queue);
            let before = q.current().map(|e| e.id);
            let out = edit(&mut q)?;
            (out, q.revision(), before, q.current().map(|e| e.id))
        };
        self.emit(EngineEvent::QueueUpdated { revision: rev });
        let active = lock(&self.inner.play).state != PlaybackState::Idle;
        if active && before != after {
            match after {
                Some(entry) => {
                    // Claim the intent now, so a resolve still running for the
                    // removed entry can't commit after this edit.
                    self.begin();
                    let me = self.clone();
                    runtime::spawn(async move {
                        if let Err(e) = me.play_entry(entry, 0).await {
                            tracing::warn!(error = %e, "couldn't play the new current entry");
                        }
                    });
                }
                None => self.stop_playback(),
            }
            self.save_session();
            return Ok(out);
        }
        self.after_queue_change();
        self.save_session();
        Ok(out)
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
        self.after_queue_change();
    }

    // ---- playback ----------------------------------------------------------

    /// Resolve and load `entry`. Async because resolving can take seconds.
    ///
    /// Returns once the player has been told to load it, or straight away with `Ok`
    /// when a newer selection superseded this one while it resolved. A failure that
    /// still belongs to the latest selection leaves playback in `Error` (never stuck in
    /// `Loading`) and is announced with [`EngineEvent::PlaybackFailed`].
    pub async fn play_entry(&self, entry: QueueEntryId, start_ms: u64) -> Result<()> {
        self.carry_on_old_moment(entry);
        self.load_entry(entry, start_ms, true).await
    }

    /// `asked`: the listener chose this. Otherwise the queue moved on by itself, and the
    /// song waits paused if they paused, or the sleep timer ended, in the meantime.
    async fn load_entry(&self, entry: QueueEntryId, start_ms: u64, asked: bool) -> Result<()> {
        if asked {
            self.wake_up();
        }
        let track = {
            let mut q = lock(&self.inner.queue);
            q.set_current(entry)?;
            q.current()
                .map(|e| e.track.clone())
                .ok_or_else(|| Error::not_found("entry"))?
        };
        let (generation, was_loaded) = {
            let mut p = lock(&self.inner.play);
            p.generation += 1;
            p.state = PlaybackState::Loading;
            p.position_ms = start_ms;
            p.resume_at = None;
            p.finished = None;
            p.wants_playing |= asked;
            p.retries = 0;
            p.listened = false;
            (p.generation, p.loaded)
        };
        if was_loaded {
            // The old song must not keep playing under the new title while the new
            // one is looked up, nor carry on if that lookup fails.
            self.send(PlayerCommand::Pause);
        }
        self.emit(EngineEvent::TrackChanged {
            track: Some(track.id.clone()),
        });
        self.emit(EngineEvent::PlaybackStateChanged {
            state: PlaybackState::Loading,
        });
        let ready = {
            let mut p = lock(&self.inner.preload);
            if p.entry == Some(entry) {
                p.ready.take()
            } else {
                None
            }
        };
        let mut prepared = match ready {
            Some(p) => Ok(p),
            None => self.prepare(&track.id).await,
        };
        if let Err(e) = &prepared
            && worth_retrying(e)
            && self.is_current(generation)
        {
            // Bot checks and network blips often clear within a second or two.
            tracing::info!(track = %track.id, error = %e, "retrying the stream lookup once");
            tokio::time::sleep(RESOLVE_RETRY_DELAY).await;
            if !self.is_current(generation) {
                return Ok(());
            }
            prepared = self.prepare(&track.id).await;
        }
        self.commit_load(generation, entry, &track.id, prepared, start_ms)
            .await
    }

    /// Starts a new playback intent, invalidating every one before it.
    fn begin(&self) -> u64 {
        let mut p = lock(&self.inner.play);
        p.generation += 1;
        p.generation
    }

    fn is_current(&self, generation: u64) -> bool {
        lock(&self.inner.play).generation == generation
    }

    /// The single commit point for loads: drops superseded work, turns a failure into
    /// a terminal state, otherwise swaps the Current handle and sends Load.
    async fn commit_load(
        &self,
        generation: u64,
        entry: QueueEntryId,
        track: &TrackId,
        prepared: Result<Prepared>,
        start_ms: u64,
    ) -> Result<()> {
        let _commit = self.inner.commit.lock().await;
        if !self.is_current(generation) {
            return Ok(());
        }
        let location = match prepared {
            Ok(p) => self.serve(HandleRole::Current, p).await,
            Err(e) => Err(e),
        };
        let location = match location {
            Ok(l) => l,
            Err(error) => {
                lock(&self.inner.play).state = PlaybackState::Error;
                self.emit(EngineEvent::PlaybackStateChanged {
                    state: PlaybackState::Error,
                });
                self.emit(EngineEvent::PlaybackFailed {
                    track: track.clone(),
                    error: error.clone(),
                });
                return Err(error);
            }
        };
        // A Load drops the player's preload, so only our record of it is reset here.
        self.forget_preload();
        let autoplay = {
            let mut p = lock(&self.inner.play);
            p.loaded = true;
            if !p.wants_playing {
                p.state = PlaybackState::Paused;
            }
            p.wants_playing
        };
        self.send(PlayerCommand::Load {
            entry,
            location,
            start_ms,
            autoplay,
        });
        drop(_commit);
        self.after_queue_change();
        Ok(())
    }

    /// Resolves `id` without touching any live handle. Chunked streams go through the
    /// shared cache, so playback and Save share one transfer; others play directly.
    async fn prepare(&self, id: &TrackId) -> Result<Prepared> {
        if let Some(path) = self.saved_file(id) {
            return Ok(Prepared::Saved(path));
        }
        if let Some(path) = self.copy_without_network(id).await {
            return Ok(Prepared::Saved(path));
        }
        let pref = self.streaming_preference();
        let stream = self.inner.registry.resolve(id, &pref).await?;
        if !media::Media::wants(&stream) {
            return Ok(Prepared::Remote(stream));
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
        Ok(Prepared::Cached(asset, stream))
    }

    /// Hands a prepared stream to `role`, revoking what that role served before.
    async fn serve(&self, role: HandleRole, p: Prepared) -> Result<StreamLocation> {
        Ok(match p {
            Prepared::Saved(path) => StreamLocation::File { path },
            Prepared::Remote(stream) => StreamLocation::Remote { stream },
            Prepared::Cached(asset, stream) => StreamLocation::Proxied {
                url: self.inner.media.serve(role, asset).await?,
                stream,
            },
        })
    }

    /// Why the library on disk couldn't be opened, if it couldn't. The engine then
    /// runs on an empty in-memory library and the file is left untouched, so
    /// nothing in it is lost, but changes made now aren't kept. The warning event
    /// is sent before anyone listens, so the app asks for this at start.
    pub fn library_problem(&self) -> Option<String> {
        lock(&self.inner.library_problem).clone()
    }

    /// Sets how many bytes of streamed songs are kept for quick replays, and trims
    /// the cache to it. Saved songs don't count and are never removed.
    pub fn set_cache_limit(&self, bytes: u64) -> Result<()> {
        self.inner.library.set_setting(CACHE_LIMIT_KEY, &bytes)?;
        self.inner.media.set_limit(bytes);
        self.inner.media.prune_soon();
        Ok(())
    }

    /// Empties the stream cache, except what is playing or preloaded right now.
    pub async fn clear_cache(&self) -> Result<()> {
        self.inner.media.clear().await
    }

    pub fn pause(&self) {
        lock(&self.inner.play).wants_playing = false;
        self.send(PlayerCommand::Pause);
    }
    /// Plays again. With nothing loaded (just after start, or after a stop) it
    /// loads the current entry, at the restored position if there is one.
    pub fn resume(&self) {
        self.end_old_moment();
        self.wake_up();
        let empty = !lock(&self.inner.play).loaded;
        let current = lock(&self.inner.queue).current().map(|e| e.id);
        match (empty, current) {
            (true, Some(entry)) if lock(&self.inner.play).finished == Some(entry) => {
                self.go_on();
            }
            (true, Some(entry)) => {
                let at = lock(&self.inner.play).resume_at.take().unwrap_or(0);
                let me = self.clone();
                runtime::spawn(async move {
                    if let Err(e) = me.play_entry(entry, at).await {
                        tracing::warn!(error = %e, "couldn't resume the saved queue");
                    }
                });
            }
            _ => {
                lock(&self.inner.play).wants_playing = true;
                self.send(PlayerCommand::Play);
            }
        }
    }

    /// Play after a song that ended: loads what comes next and plays it.
    fn go_on(&self) {
        {
            let mut p = lock(&self.inner.play);
            p.wants_playing = true;
            if p.state == PlaybackState::Loading {
                return; // Play was pressed twice.
            }
            p.generation += 1;
            p.state = PlaybackState::Loading;
        }
        self.emit(EngineEvent::PlaybackStateChanged {
            state: PlaybackState::Loading,
        });
        let me = self.clone();
        runtime::spawn(async move {
            let step = lock(&me.inner.queue).advance(Trigger::Skip);
            // Not `asked`: Pause during the load must hold.
            if let Err(e) = me.follow(step, false).await {
                tracing::warn!(error = %e, "couldn't go on with the queue");
            }
        });
    }

    pub fn seek(&self, position_ms: u64) {
        self.send(PlayerCommand::Seek { position_ms });
    }

    pub async fn next(&self) -> Result<()> {
        self.end_old_moment();
        let step = lock(&self.inner.queue).advance(Trigger::Skip);
        self.follow(step, true).await
    }

    /// Acts on the queue planner's decision.
    /// Plays `entry` as the queue moves on by itself. A song that can't be played
    /// at all (removed, region-locked, file gone) is skipped with a notice instead
    /// of stopping the queue, up to [`MAX_AUTO_SKIPS`] in a row.
    async fn play_continuing(&self, mut entry: QueueEntryId, asked: bool) -> Result<()> {
        for _ in 0..MAX_AUTO_SKIPS {
            let generation = lock(&self.inner.play).generation + 1;
            match self.load_entry(entry, 0, asked).await {
                Err(e @ (Error::Unavailable { .. } | Error::NotFound { .. }))
                    if self.is_current(generation) =>
                {
                    self.emit(EngineEvent::Warning {
                        message: format!("Skipped a song that can't be played: {e}"),
                    });
                    let (stops, step) = {
                        let mut q = lock(&self.inner.queue);
                        (q.stops_here(), q.advance(Trigger::Unplayable))
                    };
                    match step {
                        Advance::Play(next) => entry = next,
                        // The listener wanted the music to stop after this song.
                        Advance::Stop if stops => {
                            self.rest(0);
                            return Ok(());
                        }
                        _ => return Err(e),
                    }
                    let rev = lock(&self.inner.queue).revision();
                    self.emit(EngineEvent::QueueUpdated { revision: rev });
                }
                other => return other,
            }
        }
        self.load_entry(entry, 0, asked).await
    }

    async fn follow(&self, step: Advance, asked: bool) -> Result<()> {
        let rev = lock(&self.inner.queue).revision();
        self.emit(EngineEvent::QueueUpdated { revision: rev });
        let generation = lock(&self.inner.play).generation;
        let refill = match step {
            Advance::NeedLinked => {
                let loaded = self.load_linked(1).await;
                if !self.is_current(generation) {
                    return Ok(()); // The listener chose something else meanwhile.
                }
                let step = match loaded {
                    Ok(()) => lock(&self.inner.queue).advance(Trigger::Skip),
                    Err(e) => {
                        self.emit(EngineEvent::Warning {
                            message: format!("The next playlist couldn't be loaded: {e}"),
                        });
                        lock(&self.inner.queue).advance_past_linked(Trigger::Skip)
                    }
                };
                return Box::pin(self.follow(step, asked)).await;
            }
            Advance::Play(e) => return self.play_continuing(e, asked).await,
            Advance::RestorePrevious {
                entry: Some(e),
                position_ms,
            } => return self.load_entry(e, position_ms, asked).await,
            Advance::NeedRadio => self.fetch_radio(1).await.map_err(|e| ("Radio", e)),
            Advance::NeedFallback(p) => self
                .fetch_fallback(&p)
                .await
                .map_err(|e| ("The fallback playlist", e)),
            Advance::RestorePrevious { entry: None, .. } | Advance::Stop => {
                self.rest_finished(self.linked_waits());
                return Ok(());
            }
        };
        if !self.is_current(generation) {
            return Ok(());
        }
        let mut waits = self.linked_waits();
        match refill {
            Ok(_) => {
                // Only a Play can come back now: the queue has entries after the current
                // one again. Anything else means it ran out and stops below.
                let again = lock(&self.inner.queue).advance(Trigger::Skip);
                if let Advance::Play(e) = again {
                    let rev = lock(&self.inner.queue).revision();
                    self.emit(EngineEvent::QueueUpdated { revision: rev });
                    return self.play_continuing(e, asked).await;
                }
            }
            Err((what, e)) => {
                tracing::warn!(error = %e, "{what} couldn't continue");
                waits |= worth_retrying(&e) || e.is_retryable();
                self.emit(EngineEvent::Warning {
                    message: format!("{what} couldn't continue: {e}"),
                });
            }
        }
        self.rest_finished(waits);
        Ok(())
    }

    /// Whether a linked playlist is still to come. When the queue has run out, that means
    /// it couldn't be loaded.
    fn linked_waits(&self) -> bool {
        !lock(&self.inner.queue).linked_playlists().is_empty()
    }

    /// The song `ended` finished and the music stops there, after the queue took `step`.
    pub(crate) fn rest_after(&self, ended: QueueEntryId, step: Advance) {
        match step {
            Advance::RestorePrevious { position_ms, .. } => self.rest(position_ms),
            Advance::Play(_) => self.rest(0),
            _ => {
                // Tried on a copy: this only asks whether something would follow.
                let mut q = lock(&self.inner.queue).clone();
                let waits = q.current().map(|e| e.id) == Some(ended)
                    && matches!(
                        q.advance(Trigger::Skip),
                        Advance::NeedLinked | Advance::NeedRadio | Advance::NeedFallback(_)
                    );
                self.rest_finished(waits);
            }
        }
    }

    /// The music stops by itself: the queue ran out, a stop point was reached or the sleep
    /// timer ended. Everything stays queued, and Play goes on from the current entry at
    /// `position_ms`.
    pub(crate) fn rest(&self, position_ms: u64) {
        self.rest_at(position_ms, false);
    }

    /// Like [`Engine::rest`] after the current entry ended. If something `waits` to be
    /// loaded behind it, Play goes on with that; otherwise it plays the entry again.
    fn rest_finished(&self, waits: bool) {
        self.rest_at(0, waits);
    }

    fn rest_at(&self, position_ms: u64, waits: bool) {
        self.stop_playback();
        let current = lock(&self.inner.queue).current().map(|e| e.id);
        {
            let mut p = lock(&self.inner.play);
            p.wants_playing = false;
            p.position_ms = position_ms;
            p.resume_at = Some(position_ms);
            p.finished = current.filter(|_| waits);
        }
        let revision = lock(&self.inner.queue).revision();
        self.emit(EngineEvent::QueueUpdated { revision });
        self.emit(EngineEvent::PlaybackStateChanged {
            state: PlaybackState::Idle,
        });
        self.save_session();
    }

    fn stop_playback(&self) {
        // A Stop drops the player's preload too.
        self.forget_preload();
        {
            let mut p = lock(&self.inner.play);
            p.generation += 1;
            p.state = PlaybackState::Idle;
            p.loaded = false;
        }
        self.send(PlayerCommand::Stop);
        self.inner.media.release(HandleRole::Current);
        self.emit(EngineEvent::TrackChanged { track: None });
    }

    // ---- radio and fallback ----------------------------------------------------

    /// Adds the next page of radio after the queue when fewer than `low_water` entries
    /// are left, and returns how many tracks it added. Radio continues from the last track the listener chose; when that seed's
    /// radio runs out it reseeds from the last track. Tracks already queued are skipped.
    async fn fetch_radio(&self, low_water: usize) -> Result<usize> {
        let in_moment = self.moment().is_some();
        if !self.has(Feature::Radio) && !in_moment {
            return Ok(0);
        }
        let mut cursor = self.inner.radio.lock().await;
        let queue = self.which_queue();
        let (seed, last) = {
            let q = lock(&self.inner.queue);
            if !q.wants_radio(low_water) {
                // Already refilled (by the other path or the listener), or radio is off.
                return Ok(0);
            }
            (
                q.radio_seed().cloned(),
                q.snapshot().entries.last().map(|e| e.track.clone()),
            )
        };
        if in_moment {
            match self.continue_moment().await {
                Ok(None) => return Ok(0),
                Ok(Some(n)) if n > 0 => return Ok(n),
                // Radio from its last song stays closest to the mood.
                Ok(_) => tracing::info!("no more songs for this moment"),
                Err(e) => tracing::warn!(error = %e, "couldn't continue the moment"),
            }
            if !self.has(Feature::Radio) {
                return Ok(0);
            }
        }
        let Some(mut seed) = seed else {
            return Ok(0);
        };
        let mut next = None;
        if cursor.seed.as_ref() == Some(&seed.id) {
            match cursor.next.clone() {
                Some(c) => next = Some(c),
                None => match last {
                    Some(l) if l.id != seed.id => seed = l,
                    _ => {}
                },
            }
        }
        let source = self
            .inner
            .registry
            .source(seed.id.source())
            .cloned()
            .ok_or_else(|| Error::unsupported(format!("no source for {}", seed.id.source())))?;
        if !source.capabilities().radio {
            return Err(Error::unsupported(format!(
                "radio from {}",
                source.display_name()
            )));
        }
        if source.availability() == Availability::Offline {
            return Err(Error::Offline);
        }
        let page = source.radio(&seed.id, next.as_ref()).await?;
        cursor.seed = Some(seed.id.clone());
        cursor.next = page.next;
        let reason = Reason {
            code: "radio".into(),
            text: format!("Radio from {}", seed.title),
            source: source.id().to_string(),
            algorithm_version: RADIO_ALGORITHM_VERSION,
        };
        let blocks = self.blocked();
        let added = {
            let mut q = lock(&self.inner.queue);
            if self.which_queue() != queue {
                // A moment started or ended meanwhile, and its queue is another one.
                return Ok(0);
            }
            self.mark_suggestions(&mut q, Some(&seed.id));
            let mut seen = std::collections::HashSet::new();
            let tracks: Vec<_> = page
                .items
                .into_iter()
                .filter(|t| !blocks.blocks(t))
                .filter(|t| !q.contains_track(&t.id) && seen.insert(t.id.clone()))
                .map(|t| (t, reason.clone()))
                .collect();
            let n = tracks.len();
            let rev = q.revision();
            q.refresh_radio(rev, tracks, |t| blocks.blocks(t))?;
            n
        };
        Ok(added)
    }

    /// Adds the fallback playlist after the queue and returns how many tracks it added.
    async fn fetch_fallback(&self, id: &PlaylistId) -> Result<usize> {
        let queue = self.which_queue();
        let tracks = self.playlist_songs(id).await?;
        let mut q = lock(&self.inner.queue);
        if tracks.is_empty() || self.which_queue() != queue {
            return Ok(0);
        }
        self.mark_suggestions(&mut q, None);
        Ok(q.append_fallback(tracks).len())
    }

    /// A playlist's songs: from the library, its source, else a playlist provider.
    async fn playlist_songs(&self, id: &PlaylistId) -> Result<Vec<Track>> {
        let mut tracks = Vec::new();
        if let Some(own) = self.own_playlist(id)? {
            tracks = own.tracks;
        } else if let Some(source) = self.inner.registry.source(id.source()).cloned() {
            let mut next = None;
            loop {
                let page = match source.playlist_tracks(id, next.as_ref()).await {
                    Ok(p) => p,
                    Err(e) => match self.followed_playlist(id) {
                        Some(stored) => {
                            tracing::info!(error = %e, "using the stored copy of a playlist");
                            tracks = stored.tracks;
                            break;
                        }
                        None => return Err(e),
                    },
                };
                tracks.extend(page.items);
                next = page.next;
                if next.is_none() || tracks.len() >= FALLBACK_MAX_TRACKS {
                    break;
                }
            }
        } else {
            let mut found = None;
            for p in self.inner.registry.providers() {
                match p.entries(id, None).await {
                    Ok(page) => {
                        found = Some(page);
                        break;
                    }
                    Err(Error::NotFound { .. } | Error::Unsupported { .. }) => continue,
                    Err(e) => return Err(e),
                }
            }
            let page = found.ok_or_else(|| Error::not_found("fallback playlist"))?;
            // Text-only entries need matching against sources, which arrives with
            // imports; until then they are skipped.
            tracks.extend(page.items.into_iter().filter_map(|e| match e {
                PlaylistEntry::Track(t) => Some(t),
                PlaylistEntry::Unresolved(_) => None,
            }));
        }
        tracks.truncate(FALLBACK_MAX_TRACKS);
        Ok(tracks)
    }

    // ---- keeping ahead of the player ---------------------------------------------

    /// Loads the next linked playlist or tops up radio in the background when the queue is
    /// running low, and preloads whatever
    /// plays next.
    fn after_queue_change(&self) {
        if lock(&self.inner.queue).wants_linked(RADIO_LOW_WATER) {
            let me = self.clone();
            runtime::spawn(async move {
                // The end-of-queue path retries and reports it to the listener.
                if let Err(e) = me.load_linked(RADIO_LOW_WATER).await {
                    tracing::debug!(error = %e, "a linked playlist didn't load yet");
                }
            });
        }
        let refills = self.has(Feature::Radio) || self.moment().is_some();
        if refills && lock(&self.inner.queue).wants_radio(RADIO_LOW_WATER) {
            let me = self.clone();
            runtime::spawn(async move {
                match me.fetch_radio(RADIO_LOW_WATER).await {
                    Ok(n) if n > 0 => {
                        let rev = lock(&me.inner.queue).revision();
                        me.emit(EngineEvent::QueueUpdated { revision: rev });
                        me.sync_preload();
                    }
                    Ok(_) => {}
                    // The end-of-queue path retries and reports it to the listener.
                    Err(e) => tracing::debug!(error = %e, "radio top-up failed"),
                }
            });
        }
        self.sync_preload();
    }

    /// Preloads the planned next entry, or clears a preload the queue no longer plans.
    fn sync_preload(&self) {
        // Nothing to hand over to until something is playing.
        if lock(&self.inner.play).state == PlaybackState::Idle {
            return;
        }
        let want = {
            let q = lock(&self.inner.queue);
            let next = q.planned_next().filter(|_| !self.sleeps_after_this_song());
            next.and_then(|id| {
                q.snapshot()
                    .entries
                    .iter()
                    .find(|e| e.id == id)
                    .map(|e| (id, e.track.id.clone()))
            })
        };
        let position_ms = lock(&self.inner.play).position_ms;
        let early = !self.may_preload(position_ms);
        let (generation, want) = {
            let mut p = lock(&self.inner.preload);
            // Too early for a new preload; one already made stays if it still fits.
            let want = want.filter(|w| !early || p.entry == Some(w.0));
            if p.entry == want.as_ref().map(|w| w.0) {
                return;
            }
            if p.entry.take().is_some() {
                self.send(PlayerCommand::ClearPreload);
                self.inner.media.release(HandleRole::Next);
            }
            p.ready = None;
            p.generation += 1;
            p.entry = want.as_ref().map(|w| w.0);
            (p.generation, want)
        };
        let Some((entry, track)) = want else { return };
        let me = self.clone();
        runtime::spawn(async move {
            let _turn = me.inner.preload_turn.lock().await;
            let current = || lock(&me.inner.preload).generation == generation;
            if !current() {
                return;
            }
            let served = match me.prepare(&track).await {
                Ok(p) if current() => {
                    {
                        // Check and store under one lock: a queue change in between
                        // would otherwise leave this song's stream under the next
                        // entry, and playing that entry would play the wrong song.
                        let mut pre = lock(&me.inner.preload);
                        if pre.generation == generation {
                            pre.ready = Some(p.clone());
                        }
                    }
                    me.serve(HandleRole::Next, p).await.map(Some)
                }
                Ok(_) => Ok(None),
                Err(e) => Err(e),
            };
            match served {
                Ok(Some(location)) => me.send(PlayerCommand::Preload { entry, location }),
                Ok(None) => {}
                Err(e) => {
                    // Not fatal: the entry is resolved again when it is reached.
                    tracing::debug!(error = %e, "preload failed");
                    let mut p = lock(&me.inner.preload);
                    if p.generation == generation {
                        p.entry = None;
                        p.ready = None;
                    }
                }
            }
        });
    }

    /// Clears the preload, here and in the player.
    fn drop_preload(&self) {
        let made = lock(&self.inner.preload).entry.is_some();
        self.forget_preload();
        if made {
            self.send(PlayerCommand::ClearPreload);
        }
    }

    /// Forgets the preload without telling the player, for commands that already
    /// drop it (Load, Stop).
    fn forget_preload(&self) {
        let mut p = lock(&self.inner.preload);
        p.generation += 1;
        p.ready = None;
        if p.entry.take().is_some() {
            self.inner.media.release(HandleRole::Next);
        }
    }

    /// Feed every event from the Dart player in here.
    pub async fn on_player_event(&self, ev: PlayerEvent) -> Result<()> {
        let current = lock(&self.inner.queue).current().map(|e| e.id);
        self.sleep_hears(&ev, current);
        match ev {
            PlayerEvent::State { entry, state } => {
                if entry.is_some() && entry != current {
                    return Ok(()); // late event from a previous track
                }
                lock(&self.inner.play).state = state;
                self.emit(EngineEvent::PlaybackStateChanged { state });
                if state == PlaybackState::Paused {
                    self.save_session();
                }
            }
            PlayerEvent::Position {
                entry, position_ms, ..
            } if Some(entry) == current => {
                let (first_listen, save, before) = {
                    let mut p = lock(&self.inner.play);
                    let before = std::mem::replace(&mut p.position_ms, position_ms);
                    let save = position_ms.abs_diff(p.saved_position_ms) >= SESSION_SAVE_EVERY_MS;
                    let crossed = !p.listened && position_ms >= LISTEN_THRESHOLD_MS;
                    p.listened |= crossed;
                    (crossed, save, before)
                };
                if !self.may_preload(before) && self.may_preload(position_ms) {
                    self.sync_preload();
                }
                if first_listen {
                    self.record_listen(position_ms);
                }
                if save {
                    self.save_session();
                }
            }
            PlayerEvent::AdvancedTo { entry } => {
                let (track, too_far) = {
                    let mut q = lock(&self.inner.queue);
                    let too_far = q.stops_here() && current != Some(entry);
                    q.set_current(entry)?;
                    (q.current().map(|e| e.track.id.clone()), too_far)
                };
                if too_far {
                    // The stop was set in the song's last moment, after the player had
                    // already gone on.
                    self.pause();
                }
                {
                    let mut p = lock(&self.inner.preload);
                    if p.entry == Some(entry) {
                        // The preloaded handle is the one playing now.
                        p.entry = None;
                        p.ready = None;
                        p.generation += 1;
                        self.inner
                            .media
                            .promote(HandleRole::Next, HandleRole::Current);
                    }
                }
                {
                    let mut p = lock(&self.inner.play);
                    p.position_ms = 0;
                    p.retries = 0;
                    p.listened = false;
                }
                self.emit(EngineEvent::TrackChanged { track });
                self.sleep_after_advance();
                self.after_queue_change();
                self.save_session();
            }
            PlayerEvent::Ended { entry } if Some(entry) == current => {
                // The song has finished: nothing is audible, so moving on needs no Pause.
                lock(&self.inner.play).loaded = false;
                if self.sleep_after_ended(entry) {
                    return Ok(());
                }
                let (step, stops) = {
                    let mut q = lock(&self.inner.queue);
                    let stops = q.stops_here();
                    (q.advance(Trigger::Ended), stops)
                };
                if stops && step == Advance::Stop {
                    self.rest_after(entry, step);
                } else {
                    self.follow(step, false).await?
                }
            }
            PlayerEvent::Error {
                entry: Some(entry),
                kind,
                message,
            } if Some(entry) == current => {
                // Expired URL, dropped connection or an unknown hiccup: look the
                // stream up again once and resume where we were. A file that
                // can't be decoded won't get better, so that fails straight away.
                let (retry, pos) = {
                    let mut p = lock(&self.inner.play);
                    p.retries += 1;
                    (
                        kind != PlayerErrorKind::Decode && p.retries <= 1,
                        p.position_ms,
                    )
                };
                let track = lock(&self.inner.queue).current().map(|e| e.track.clone());
                match track {
                    Some(t) if retry => {
                        tracing::info!(track = %t.id, ?kind, %message, "player error; retrying once");
                        // Same intent, so no new generation: a skip during the
                        // re-resolve supersedes it.
                        let generation = lock(&self.inner.play).generation;
                        let prepared = self.prepare(&t.id).await;
                        self.commit_load(generation, entry, &t.id, prepared, pos)
                            .await?;
                    }
                    Some(t) => {
                        tracing::warn!(track = %t.id, ?kind, %message, "player error; giving up");
                        lock(&self.inner.play).state = PlaybackState::Error;
                        self.emit(EngineEvent::PlaybackStateChanged {
                            state: PlaybackState::Error,
                        });
                        self.emit(EngineEvent::PlaybackFailed {
                            track: t.id,
                            error: player_error(kind, message),
                        });
                    }
                    None => {}
                }
            }
            PlayerEvent::Error { message, .. } => {
                // About an entry that isn't playing (a preload): not worth a
                // message, the real load will report its own failure.
                tracing::debug!(%message, "player error for another entry");
            }
            _ => {}
        }
        Ok(())
    }
}

/// A song counts as listened to (history, "Recently played") after this much play.
pub const LISTEN_THRESHOLD_MS: u64 = 30_000;

impl Engine {
    fn record_listen(&self, played_ms: u64) {
        let Some(entry) = lock(&self.inner.queue).current().cloned() else {
            return;
        };
        // A moment is not the listener's general taste: nothing about it is written down.
        if self.heard_in_moment(&entry) {
            return;
        }
        let event = music_library::ListenEvent {
            track: entry.track.id.clone(),
            played_at: now_unix_ms() as i64,
            played_ms,
            manual: entry.origin == EntryOrigin::Manual,
            device: self.inner.env.device_id.0.clone(),
        };
        if let Err(e) = self.inner.library.record_listen(&event) {
            tracing::warn!(error = %e, "couldn't record the listen");
        }
    }
}

/// Wait before the one automatic retry of a failed stream lookup.
pub const RESOLVE_RETRY_DELAY: std::time::Duration = std::time::Duration::from_millis(1_500);

/// Failures that often clear on their own within seconds.
fn worth_retrying(e: &Error) -> bool {
    matches!(
        e,
        Error::Network { .. } | Error::RateLimited { .. } | Error::BlockedByProvider { .. }
    )
}

/// What a player failure means to the listener.
fn player_error(kind: PlayerErrorKind, message: String) -> Error {
    match kind {
        PlayerErrorKind::Forbidden => Error::BlockedByProvider {
            retry_after_ms: None,
        },
        PlayerErrorKind::Network => Error::Network { message },
        PlayerErrorKind::Decode => Error::Unavailable {
            reason: music_core::UnavailableReason::Other,
        },
        PlayerErrorKind::Other => Error::Internal { message },
    }
}

/// Unplayable songs skipped in a row before the queue gives up.
pub const MAX_AUTO_SKIPS: usize = 3;

/// Library setting that holds the queue and position between launches.
pub const SESSION_KEY: &str = "session.v1";
/// How much play passes between position saves.
pub const SESSION_SAVE_EVERY_MS: u64 = 10_000;

/// What reopening the app restores.
#[derive(serde::Serialize, serde::Deserialize)]
struct Session {
    queue: Queue,
    position_ms: u64,
    /// See [`PlayState::finished`].
    #[serde(default)]
    finished: Option<QueueEntryId>,
}

impl Engine {
    /// Saves the queue and position, so reopening the app (after Android closed
    /// it, or a restart) continues where the listener was. Only on this device.
    /// False if that failed; it is tried again with the next change.
    fn save_session(&self) -> bool {
        let queue = lock(&self.inner.queue).clone();
        let (position_ms, finished) = {
            let mut p = lock(&self.inner.play);
            p.saved_position_ms = p.position_ms;
            (p.resume_at.unwrap_or(p.position_ms), p.finished)
        };
        let session = Session {
            queue,
            position_ms,
            finished,
        };
        let saved = self.inner.library.set_setting(SESSION_KEY, &session);
        if let Err(e) = &saved {
            tracing::warn!(error = %e, "couldn't save the queue");
        }
        saved.is_ok()
    }

    /// Restores the saved queue, paused: nothing plays until the listener
    /// presses Play, which starts at the saved position. A saved session this
    /// version can't read is ignored rather than failing start-up.
    pub fn restore_session(&self) {
        let session = match self.inner.library.setting::<Session>(SESSION_KEY) {
            Ok(Some(s)) => s,
            Ok(None) => return,
            Err(e) => {
                tracing::warn!(error = %e, "saved queue unreadable; starting empty");
                return;
            }
        };
        let rev = {
            let mut q = lock(&self.inner.queue);
            *q = session.queue;
            if !self.has(Feature::LinkedPlaylists) {
                q.take_linked();
            }
            if !self.has(Feature::QueuePoints)
                && let Err(e) = q.set_point(None, None)
            {
                tracing::warn!(error = %e, "couldn't clear the queue's stop");
            }
            q.revision()
        };
        {
            let mut p = lock(&self.inner.play);
            p.position_ms = session.position_ms;
            p.saved_position_ms = session.position_ms;
            p.resume_at = Some(session.position_ms);
            p.finished = session.finished;
        }
        self.emit(EngineEvent::QueueUpdated { revision: rev });
    }
}
