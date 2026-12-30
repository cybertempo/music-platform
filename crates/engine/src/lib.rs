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
mod cause;
mod commands;
mod connection;
mod data_saver;
mod links;
mod media;
pub mod moment;
mod playlists;
pub mod queue;
pub mod registry;
pub mod runtime;
mod steps;
mod taste;
pub mod trouble;

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard};

use music_core::{
    AudioFilter, AudioPreference, Availability, Continuation, EngineEvent, Error, Feature,
    FilterContext, HostEnv, Origin, PlaybackState, PlayerCommand, PlayerErrorKind, PlayerEvent,
    PlayerReport, PlaylistEntry, PlaylistId, QueueEntryId, Result, StreamLocation, Track, TrackId,
    compose_af,
};
use tokio::sync::{mpsc, watch};

pub use bus::{EventBus, Subscription};
pub use commands::{
    BROWSE_TIMEOUT, COLLECTION_TIMEOUT, HomeView, MAX_COLLECTION_TRACKS, PERSONAL_SHELF_LEN,
    PlaylistView, RESTART_THRESHOLD_MS, SEARCH_TIMEOUT, SourceResults,
};
pub use connection::Connection;
pub use data_saver::{DataSaver, DataSaverMode, LATE_PRELOAD_MS, SAVER_MAX_KBPS};
pub use media::HandleRole;
pub use moment::{ActiveMoment, MomentKind};
pub use music_library::Library;
pub use playlists::{LibraryEntry, LibraryPlaylistView};
pub use queue::{
    Advance, EndBehaviour, EntryOrigin, LinkRule, LinkedPlaylist, MAX_LINKED_PLAYLISTS, Queue,
    QueueEntry, QueuePoint, QueueSnapshot, Reason, RepeatMode, ShuffleMode, Trigger,
};
pub use registry::Registry;
use steps::{Plan, Request, Turn};
pub use taste::{MAX_SUGGESTED_ARTISTS, MIX_LEN};
use trouble::{Claim, Outcome};
pub use trouble::{OFFLINE_WAIT, Trouble, TroubleState};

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
    /// The trouble the current song is in, see `trouble.rs`.
    episode: Option<trouble::Episode>,
    /// What is being done about it.
    recovery: Option<trouble::Recovery>,
    /// Numbers them.
    recoveries: u64,
    pace: trouble::Pace,
    /// The player said the song ended while it was being loaded again.
    ended_meanwhile: bool,
    /// The number of the Load the player was given last; 0 after a Stop.
    load: u32,
    /// How many there were.
    loads: u32,
    /// The newest state and position reported about that load.
    last_state: u32,
    last_position: u32,
    /// The length the player found, once it knows.
    duration_ms: Option<u64>,
    /// How much of the current song was heard. See [`Heard`].
    heard: Heard,
    /// Playback intent. Every selection, skip, stop and removal bumps it; slow work
    /// for an older intent is dropped at the commit point instead of reaching the
    /// player or replacing the live proxy handle.
    generation: u64,
    /// How many things the listener asked for, see [`Request`].
    asked: u64,
    /// The newest choice that plays, or has played.
    landed: Request,
    /// The newest choice of a song or a collection, not just Next or Play. It may still be
    /// looked up.
    picked: Request,
    /// The last Pause, until Play is pressed.
    paused_at: Request,
    /// Where the restored session left off; the first Play starts there.
    resume_at: Option<u64>,
    /// The current entry has played to its end, and what follows it still has to be loaded
    /// (a linked playlist, radio, the fallback). Play goes on there, not with the entry.
    finished: Option<QueueEntryId>,
    /// A Load reached the player and no Stop followed. Play with nothing loaded
    /// (after start-up or a stop) loads the current entry instead. The player's own
    /// state can't tell: it reports states with no entry while empty.
    loaded: bool,
    /// The current entry, or what follows it, is being looked up. What the player still
    /// reports is about the song before.
    loading: bool,
    /// The listener wants sound: set by a selection or Play, cleared by Pause.
    /// A song that finishes loading starts only if this still holds, so Pause
    /// during a slow lookup (from the lock screen or a headset) isn't lost.
    wants_playing: bool,
    /// The song followed the one before; the listener didn't just choose it.
    by_itself: bool,
    /// The filters the player was given last.
    filters: Option<String>,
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
    /// A complete copy in the cache, which plays without one too.
    Copy(std::path::PathBuf),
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
    /// What was preloaded when something else was chosen. That the player went on to it
    /// just before is old news by then.
    dropped: Option<QueueEntryId>,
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
    /// What the screens say about a song that broke.
    trouble: watch::Sender<Option<Trouble>>,
    connection: watch::Sender<Connection>,
    bus: EventBus,
    queue: Mutex<Queue>,
    play: Mutex<PlayState>,
    /// Held while the session is read and written, so an older one never lands last.
    session: Mutex<()>,
    pref: Mutex<AudioPreference>,
    /// The filters playing now, by id.
    filters: Mutex<BTreeMap<String, Arc<dyn AudioFilter>>>,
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
        engine.tidy_library_soon();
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
                trouble: watch::Sender::new(None),
                connection: watch::Sender::new(Connection::default()),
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
                    episode: None,
                    filters: None,
                    recovery: None,
                    recoveries: 0,
                    pace: trouble::Pace::default(),
                    ended_meanwhile: false,
                    load: 0,
                    loads: 0,
                    last_state: 0,
                    last_position: 0,
                    duration_ms: None,
                    heard: Heard::default(),
                    generation: 0,
                    resume_at: None,
                    finished: None,
                    saved_position_ms: 0,
                    loaded: false,
                    loading: false,
                    asked: 0,
                    landed: Request::default(),
                    picked: Request::default(),
                    paused_at: Request::default(),
                    wants_playing: false,
                    by_itself: false,
                }),
                session: Mutex::new(()),
                pref: Mutex::new(AudioPreference::default()),
                filters: Mutex::default(),
                player_tx,
                commit: tokio::sync::Mutex::new(()),
                preload: Mutex::new(Preload::default()),
                preload_turn: tokio::sync::Mutex::new(()),
                radio: tokio::sync::Mutex::new(RadioCursor::default()),
                taste: Mutex::new(()),
                moment: Default::default(),
                data_saver: Default::default(),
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
    /// Where the current song is, or where Play will start it.
    pub fn playback_position_ms(&self) -> u64 {
        let p = lock(&self.inner.play);
        p.resume_at.unwrap_or(p.position_ms)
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

    /// Puts `filter` in the player's chain, replacing the one with the same id. Filters
    /// with other ids stay, so features that change the sound don't know about each
    /// other. The chain stays in place across songs.
    pub fn set_filter(&self, filter: Arc<dyn AudioFilter>) -> Result<()> {
        // Held until the chain is sent, so two changes reach the player in order.
        let mut all = lock(&self.inner.filters);
        let mut next = all.clone();
        next.insert(filter.id().to_owned(), filter);
        let chain: Vec<&dyn AudioFilter> = next.values().map(AsRef::as_ref).collect();
        let af = compose_af(&chain, &FilterContext::default())?;
        *all = next;
        self.step("sound", "effects changed");
        lock(&self.inner.play).filters = Some(af.clone());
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
        let (out, turn, moved) = {
            let mut q = lock(&self.inner.queue);
            let before = q.current().map(|e| e.id);
            let out = edit(&mut q)?;
            let after = q.current().map(|e| e.id);
            let revision = q.revision();
            self.emit(EngineEvent::QueueUpdated { revision });
            let mut p = lock(&self.inner.play);
            let active = p.state != PlaybackState::Idle;
            let turn = match after {
                _ if before == after => None,
                Some(entry) if active => Some(self.claim_with(&mut q, &mut p, entry, 0)?),
                None if active => {
                    self.stop_player(&mut p);
                    None
                }
                _ => {
                    // The position was the old entry's.
                    p.resume_at = None;
                    p.position_ms = 0;
                    None
                }
            };
            (out, turn, active && before != after)
        };
        if let Some(turn) = turn {
            let me = self.clone();
            runtime::spawn(async move {
                if let Err(e) = me.load(turn).await {
                    tracing::warn!(report = "step", error = %e, "couldn't play the new current entry");
                }
            });
        }
        if !moved {
            self.after_queue_change();
        }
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
        self.save_session();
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
        let decision = self.decide(|q, p| {
            let failed =
                p.state == PlaybackState::Error && q.current().is_some_and(|e| e.id == entry);
            let start_ms = match p.resume_at {
                Some(at) if failed && start_ms == 0 => at,
                _ => start_ms,
            };
            q.set_current(entry).is_ok().then(|| {
                let r = p.request();
                p.pick(r);
                Plan::Follow(Advance::RestorePrevious {
                    entry: Some(entry),
                    position_ms: start_ms,
                })
            })
        });
        self.carry_out(decision.ok_or_else(|| Error::not_found("queue entry"))?)
            .await
    }

    /// Looks up the song of `turn` and hands it to the player, unless something newer was
    /// decided meanwhile.
    async fn load(&self, turn: Turn) -> Result<()> {
        let Turn {
            token,
            entry,
            track,
            start_ms,
        } = turn;
        let _unfinished = self.unfinished(token, false);
        // Saved before the lookup, which can take a while: an app closed meanwhile comes
        // back with this song, not the one before.
        self.save_session();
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
            && self.still(token)
        {
            // Bot checks and network blips often clear within a second or two.
            tracing::info!(error = %e, "retrying the stream lookup once");
            tokio::time::sleep(RESOLVE_RETRY_DELAY).await;
            if !self.still(token) {
                return Ok(());
            }
            prepared = self.prepare(&track.id).await;
        }
        let claim = Claim::Turn { token, start_ms };
        if let Err(e) = &prepared
            && let Some(attempt) = self.follow_up(claim, &track.id, e)
        {
            return self.reload(entry, attempt).await;
        }
        self.commit_load(claim, entry, &track.id, prepared).await
    }

    /// The single commit point for loads: drops superseded work, turns a failure into
    /// a terminal state, otherwise swaps the Current handle and sends Load.
    async fn commit_load(
        &self,
        claim: Claim,
        entry: QueueEntryId,
        track: &TrackId,
        prepared: Result<Prepared>,
    ) -> Result<()> {
        let _commit = self.inner.commit.lock().await;
        if !claim.holds(&lock(&self.inner.play)) {
            return Ok(());
        }
        let how = match &prepared {
            Ok(Prepared::Saved(_)) => "from the saved file",
            Ok(Prepared::Copy(_)) => "from the cache",
            Ok(Prepared::Remote(_)) => "straight from the network",
            Ok(Prepared::Cached(..)) => "through the cache",
            Err(_) => "",
        };
        let location = match prepared {
            Ok(p) => self.serve(HandleRole::Current, p).await,
            Err(e) => Err(e),
        };
        {
            // Checked again in the same step as the hand-over: serving took a moment.
            let mut p = lock(&self.inner.play);
            if !claim.holds(&p) {
                return Ok(());
            }
            p.loading = false;
            p.pace = trouble::Pace::default();
            let location = match location {
                Ok(l) => l,
                Err(error) => {
                    self.fail(&mut p, track, cause::Failure::lookup(&error));
                    return Err(error);
                }
            };
            // A Load drops the player's preload, so only our record of it is reset here.
            self.forget_preload();
            self.settle(&mut p, Outcome::Loaded);
            p.loaded = true;
            if !p.wants_playing {
                p.state = PlaybackState::Paused;
            }
            let start = trouble::clock(claim.start_ms(&p));
            self.step("playback", &format!("to the player {how}, at {start}"));
            p.loads += 1;
            p.load = p.loads;
            (p.last_state, p.last_position) = (0, 0);
            self.send(PlayerCommand::Load {
                load: p.load,
                entry,
                location,
                start_ms: claim.start_ms(&p),
                autoplay: p.wants_playing,
            });
        }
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
        let pref = self.streaming_preference();
        if let Some(path) = self.copy_without_network(id, &pref).await {
            return Ok(Prepared::Copy(path));
        }
        let stream = match self.inner.registry.link(id, &pref).await {
            // Playing isn't a missing feature: something that finds songs is out of order.
            Err(Error::Unsupported { operation }) => Err(Error::internal(operation)),
            other => other,
        }?;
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
            Prepared::Saved(path) => {
                self.inner.media.serve_file(role, None);
                StreamLocation::File { path }
            }
            Prepared::Copy(path) => {
                self.inner.media.serve_file(role, Some(path.clone()));
                StreamLocation::File { path }
            }
            Prepared::Remote(stream) => {
                self.inner.media.serve_file(role, None);
                StreamLocation::Remote { stream }
            }
            Prepared::Cached(asset, stream) => StreamLocation::Proxied {
                url: self.inner.media.serve(role, asset).await?,
                stream,
            },
        })
    }

    /// Saves `id` for offline use and returns the saved file. Shares the transfer
    /// with playback when the track is playing. The save keeps running in the
    /// background if the caller stops waiting or playback moves on.
    ///
    /// The verified file is copied out of the cache (which the system may clear)
    /// into the app's own data folder, recorded in the library and pinned, so it
    /// plays with no network and is still listed after a restart.
    pub async fn save(&self, id: &TrackId) -> Result<std::path::PathBuf> {
        if let Some(path) = self.saved_file(id) {
            return Ok(path);
        }
        if !self.has(Feature::Downloads) {
            return Err(Error::unsupported("saving songs"));
        }
        let track = self.track(id).await?;
        let pref = lock(&self.inner.pref).clone();
        let stream = self.inner.registry.resolve(id, &pref).await?;
        if !media::Media::wants(&stream) {
            return Err(Error::unsupported("saving a stream of unknown length"));
        }
        let format = format!("{:?}", stream.codec).to_lowercase();
        let asset = self
            .inner
            .media
            .asset(Arc::downgrade(&self.inner.registry), id, &pref, stream)
            .await?;
        let (me, song) = (self.clone(), id.clone());
        let (dest, bytes) = tokio::spawn(async move { me.copy_from_cache(&song, &asset).await })
            .await
            .map_err(|e| Error::internal(e.to_string()))??;
        let library = &self.inner.library;
        library.pin(&track, &music_library::PinReason::Manual)?;
        library.update_download(
            id,
            &music_library::DownloadUpdate {
                state: music_library::DownloadState::Ready,
                path: Some(dest.to_string_lossy().into_owned()),
                bytes,
                format: Some(format),
                failure: None,
                // The copy has the checksum the cache noted.
                verified: true,
            },
        )?;
        Ok(dest)
    }

    /// Fills `asset` and copies it to where `id` is saved. The copy is what is checked, not
    /// the cached file: that can be damaged in between. If it was, it is repaired and copied
    /// again. Returns where the song is and its length.
    async fn copy_from_cache(
        &self,
        id: &TrackId,
        asset: &music_cache::Asset,
    ) -> Result<(std::path::PathBuf, u64)> {
        for _ in 0..3 {
            let cached = asset.save().await.map_err(|e| media::cache_error(&e))?;
            let Some(sha) = asset.sha256().await else {
                continue; // Found damaged just now.
            };
            let dest = self.saved_path(id, &cached);
            if let Some(bytes) = copy_whole(&cached, &dest, sha).await? {
                return Ok((dest, bytes));
            }
            tracing::warn!(
                report = "recovered",
                code = "cache_damaged",
                "a cached song changed while it was copied"
            );
        }
        Err(Error::internal("the cached song keeps changing on disk"))
    }

    /// Why the library on disk couldn't be opened, if it couldn't. The engine then
    /// runs on an empty in-memory library and the file is left untouched, so
    /// nothing in it is lost, but changes made now aren't kept. The warning event
    /// is sent before anyone listens, so the app asks for this at start.
    pub fn library_problem(&self) -> Option<String> {
        lock(&self.inner.library_problem).clone()
    }

    /// Every saved song, newest first (for the offline list after a restart).
    pub fn saved_tracks(&self) -> Vec<TrackId> {
        self.inner.library.offline_library().unwrap_or_else(|e| {
            tracing::warn!(error = %e, "couldn't list saved songs");
            Vec::new()
        })
    }

    /// The saved copy of `id`, if it is ready and still whole on disk.
    fn saved_file(&self, id: &TrackId) -> Option<std::path::PathBuf> {
        let d = self.inner.library.download(id).ok()??;
        if d.state != music_library::DownloadState::Ready {
            return None;
        }
        let path = std::path::PathBuf::from(d.path?);
        match std::fs::metadata(&path) {
            Ok(m) if m.is_file() && m.len() == d.bytes => Some(path),
            _ => None,
        }
    }

    /// `data_dir/offline/<id>.<ext>`, with the ID made safe for any file system.
    fn saved_path(&self, id: &TrackId, cached: &std::path::Path) -> std::path::PathBuf {
        let name: String = id
            .to_string()
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let mut file = self.inner.env.data_dir.join("offline").join(name);
        if let Some(ext) = cached.extension() {
            file.set_extension(ext);
        }
        file
    }

    /// Drops the oldest stored details of songs and artists the listener never chose, in
    /// the background, so the library doesn't grow for ever.
    fn tidy_library_soon(&self) {
        let me = self.clone();
        runtime::handle().spawn_blocking(move || match me.library().tidy() {
            Ok(0) => {}
            Ok(rows) => tracing::info!(rows, "cleared old song details"),
            Err(e) => tracing::warn!(error = %e, "couldn't clear old song details"),
        });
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
        self.pause_with(&mut lock(&self.inner.play));
    }

    fn pause_with(&self, p: &mut PlayState) {
        p.wants_playing = false;
        p.paused_at = p.request();
        self.step("playback", "pause");
        self.pause_recovery(p);
        self.send(PlayerCommand::Pause);
    }
    /// Plays again. With nothing loaded (just after start, or after a stop) it
    /// loads the current entry, at the restored position if there is one.
    pub fn resume(&self) {
        self.end_old_moment();
        let decision = self.decide(|q, p| {
            p.wants_playing = true;
            p.by_itself = false;
            p.paused_at = Request::default();
            match q.current().map(|e| e.id) {
                // The song broke and waits for its next try: that is now.
                Some(entry) if p.loading && p.recovery.is_some() => {
                    Some(Plan::Follow(Advance::RestorePrevious {
                        entry: Some(entry),
                        position_ms: p.position_ms,
                    }))
                }
                // It plays as soon as it is there.
                Some(_) if p.loading => None,
                // That song is over: what comes next is loaded and plays.
                Some(entry) if !p.loaded && p.finished == Some(entry) => {
                    Some(Plan::Follow(q.advance(Trigger::Skip)))
                }
                Some(entry) if !p.loaded => Some(Plan::Follow(Advance::RestorePrevious {
                    entry: Some(entry),
                    position_ms: p.resume_at.unwrap_or(0),
                })),
                _ => {
                    self.send(PlayerCommand::Play);
                    None
                }
            }
        });
        let Some(decision) = decision else { return };
        let me = self.clone();
        runtime::spawn(async move {
            if let Err(e) = me.carry_out(decision).await {
                tracing::warn!(report = "step", error = %e, "couldn't go on with the queue");
            }
        });
    }
    pub fn seek(&self, position_ms: u64) {
        let mut p = lock(&self.inner.play);
        p.heard.interrupted();
        self.step(
            "playback",
            &format!("moved to {}", trouble::clock(position_ms)),
        );
        if p.loading && (p.loaded || p.recovery.is_some()) {
            // The stream broke and is being loaded again; it starts there. Where the
            // player was, or that it ended, says nothing any more.
            p.position_ms = position_ms;
            p.pace = trouble::Pace::left();
            p.ended_meanwhile = false;
        } else if !p.loaded && !p.loading && p.resume_at.is_some() {
            // Nothing is loaded. Play starts there.
            p.position_ms = position_ms;
            p.resume_at = Some(position_ms);
            // Even if that song had ended.
            p.finished = None;
        }
        self.send(PlayerCommand::Seek { position_ms });
    }

    pub async fn next(&self) -> Result<()> {
        self.end_old_moment();
        let decision = self.decide(|q, p| {
            let r = p.request();
            p.land(r);
            Some(Plan::Follow(q.advance(Trigger::Skip)))
        });
        match decision {
            Some(d) => self.carry_out(d).await,
            None => Ok(()),
        }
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
        let thin_out = self.thin_out_disliked(&seed);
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
                .filter(|t| !blocks.blocks(t) && !thin_out(t))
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
        let mut tracks = self.playlist_songs(id).await?;
        let blocked = self.blocked();
        tracks.retain(|t| !blocked.blocks(t));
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
            tracks = match commands::playlist_songs(source.as_ref(), id, FALLBACK_MAX_TRACKS).await
            {
                Ok((tracks, _)) => tracks,
                Err(e) => match self.followed_playlist(id) {
                    Some(stored) => {
                        tracing::info!(error = %e, "using the stored copy of a playlist");
                        stored.tracks
                    }
                    None => return Err(e),
                },
            };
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
    /// running low, and preloads whatever plays next.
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
            q.planned_next().and_then(|id| {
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
            if p.entry == p.dropped {
                p.dropped = None;
            }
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

    /// Everything the player reports comes in here. What is about an earlier Load, or
    /// older than what was reported since, changes nothing.
    pub async fn on_player_report(&self, r: PlayerReport) -> Result<()> {
        let about = About(Some((r.load, r.seq)));
        self.on_event(about, r.event).await
    }

    /// An event about whatever is loaded now.
    pub async fn on_player_event(&self, ev: PlayerEvent) -> Result<()> {
        self.on_event(About(None), ev).await
    }

    async fn on_event(&self, about: About, ev: PlayerEvent) -> Result<()> {
        match ev {
            PlayerEvent::State { entry, state } => {
                {
                    let q = lock(&self.inner.queue);
                    let mut p = lock(&self.inner.play);
                    if !about.holds(&p) || !about.is_newer(&mut p.last_state) {
                        return Ok(());
                    }
                    if p.loading || (entry.is_some() && entry != q.current().map(|e| e.id)) {
                        return Ok(()); // late event from a previous track
                    }
                    if !p.loaded && matches!(p.state, PlaybackState::Error | PlaybackState::Paused)
                    {
                        return Ok(()); // A broken stream winding down says nothing new.
                    }
                    if p.state != state {
                        self.step("player", &format!("{state:?}").to_lowercase());
                    }
                    p.state = state;
                    if state != PlaybackState::Playing {
                        p.heard.interrupted();
                    }
                    self.emit(EngineEvent::PlaybackStateChanged { state });
                }
                if state == PlaybackState::Paused {
                    self.save_session();
                }
            }
            PlayerEvent::Position {
                entry,
                position_ms,
                sampled_at_unix_ms,
            } => {
                let Some(Sampled {
                    before,
                    heard,
                    save,
                    ended,
                }) = self.listen(about, entry, position_ms, sampled_at_unix_ms)
                else {
                    return Ok(());
                };
                if !self.may_preload(before) && self.may_preload(position_ms) {
                    self.sync_preload();
                }
                if let Some((entry, played_ms, in_moment)) = heard {
                    self.record_listen(entry, played_ms, in_moment);
                }
                if save {
                    self.save_session();
                }
                if ended {
                    self.ended(about, entry).await?;
                }
            }
            PlayerEvent::AdvancedTo { entry } => {
                let decision = self.decide(|q, p| {
                    if !about.holds(p) {
                        return None;
                    }
                    self.advanced(q, p, entry)
                });
                match decision {
                    Some(d) => self.carry_out(d).await?,
                    None if self.is_playing(entry) => {
                        self.after_queue_change();
                        self.save_session();
                    }
                    None => {}
                }
            }
            PlayerEvent::Duration { entry, duration_ms } => {
                let q = lock(&self.inner.queue);
                let mut p = lock(&self.inner.play);
                if about.holds(&p) && !p.loading && q.current().map(|e| e.id) == Some(entry) {
                    p.duration_ms = Some(duration_ms);
                }
            }
            PlayerEvent::Ended { entry } => self.ended(about, entry).await?,
            PlayerEvent::Error {
                entry: Some(entry),
                kind,
                message,
            } if self.is_playing(entry) => self.recover(about, entry, kind, message).await?,
            PlayerEvent::Error { message, .. } => {
                // About an entry that isn't playing (a preload): not worth a
                // message, the real load will report its own failure.
                tracing::debug!(%message, "player error for another entry");
            }
        }
        Ok(())
    }

    /// The player says that `entry` ended.
    async fn ended(&self, about: About, entry: QueueEntryId) -> Result<()> {
        {
            let q = lock(&self.inner.queue);
            let mut p = lock(&self.inner.play);
            if !about.holds(&p) || q.current().map(|e| e.id) != Some(entry) {
                return Ok(());
            }
            self.ends_meanwhile(&mut p);
        }
        if self.cut_off(about, entry) {
            return self.recover_cut_off(about, entry).await;
        }
        let decision = self.decide(|q, p| {
            // Only once, and not for a song that isn't the one playing any more.
            // While it is being loaded again, that was the broken stream.
            if !about.holds(p) || !p.loaded || p.loading || q.current().map(|e| e.id) != Some(entry)
            {
                return None;
            }
            Some(self.after_end(q, p))
        });
        if let Some(d) = decision {
            self.carry_out(d).await?;
        }
        Ok(())
    }

    fn is_playing(&self, entry: QueueEntryId) -> bool {
        lock(&self.inner.queue).current().map(|e| e.id) == Some(entry)
    }

    /// The current song played to its end.
    fn after_end(&self, q: &mut Queue, p: &mut PlayState) -> Plan {
        // Nothing is audible, so moving on needs no Pause.
        p.loaded = false;
        p.by_itself = true;
        let ended = q.current().map(|e| e.id);
        let stops = q.stops_here();
        let step = q.advance(Trigger::Ended);
        if stops && step == Advance::Stop {
            Plan::halt(q, ended, &step)
        } else {
            Plan::Follow(step)
        }
    }

    /// The player went on to the preloaded `entry` by itself.
    fn advanced(&self, q: &mut Queue, p: &mut PlayState, entry: QueueEntryId) -> Option<Plan> {
        if !p.loaded || lock(&self.inner.preload).dropped == Some(entry) {
            return None; // Something else was chosen since, and it is loaded instead.
        }
        if q.current().map(|e| e.id) == Some(entry)
            && lock(&self.inner.preload).entry != Some(entry)
        {
            return None; // Said twice.
        }
        let too_far = q.stops_here() && q.current().map(|e| e.id) != Some(entry);
        if q.set_current(entry).is_err() {
            // Removed just as the player reached it: what is planned instead plays.
            self.send(PlayerCommand::Pause);
            return Some(self.after_end(q, p));
        }
        // A Next that was still waiting for a song to follow has got one.
        p.generation += 1;
        self.settle(p, Outcome::Superseded);
        p.loading = false;
        p.position_ms = 0;
        p.duration_ms = None;
        p.heard = Heard::default();
        {
            let mut pre = lock(&self.inner.preload);
            if pre.entry == Some(entry) {
                // The preloaded handle is the one playing now.
                pre.entry = None;
                pre.ready = None;
                pre.generation += 1;
                self.inner
                    .media
                    .promote(HandleRole::Next, HandleRole::Current);
            }
        }
        self.emit(EngineEvent::TrackChanged {
            track: q.current().map(|e| e.track.id.clone()),
        });
        // Too far: the stop was set in the song's last moment, after the player had
        // already gone on.
        if too_far {
            self.pause_with(p);
        }
        None
    }
}

/// Which Load a report is about, and its number, if it says. Checked in the same step
/// as what the report changes: a new Load may come at any time.
#[derive(Debug, Clone, Copy)]
pub(crate) struct About(Option<(u32, u32)>);

impl About {
    pub(crate) fn holds(self, p: &PlayState) -> bool {
        self.0.is_none_or(|(load, _)| load == p.load)
    }

    /// Whether nothing newer of its kind was reported; `last` remembers the newest.
    fn is_newer(self, last: &mut u32) -> bool {
        let Some((_, seq)) = self.0 else { return true };
        if seq <= *last {
            return false;
        }
        *last = seq;
        true
    }
}

/// A song counts as listened to (history, "Recently played") after this much play.
pub const LISTEN_THRESHOLD_MS: u64 = 30_000;

/// How much of the current song was actually heard: position that moved on while music
/// played, never faster than the time that passed. Where a song starts, seeking, pauses
/// and buffering don't count.
#[derive(Debug, Default)]
struct Heard {
    ms: u64,
    /// This play has been written to the listening history.
    recorded: bool,
    /// Position and time of the previous report, while music plays on from it.
    last: Option<(u64, u64)>,
}

impl Heard {
    /// The player is at `position_ms`, as of `at` (unix ms). Returns the time heard when
    /// that first makes it a listen.
    fn sample(&mut self, playing: bool, position_ms: u64, at: u64) -> Option<u64> {
        let last = std::mem::replace(&mut self.last, playing.then_some((position_ms, at)));
        if let (true, Some((from, since))) = (playing, last) {
            let moved = position_ms.saturating_sub(from);
            self.ms += moved.min(at.saturating_sub(since));
        }
        let crossed = !self.recorded && self.ms >= LISTEN_THRESHOLD_MS;
        self.recorded |= crossed;
        crossed.then_some(self.ms)
    }

    /// Paused, buffering or seeking: what follows isn't measured from before it.
    fn interrupted(&mut self) {
        self.last = None;
    }
}

/// A song that was heard, for how long (ms), and whether it belongs to a moment.
type Listen = (QueueEntry, u64, bool);

/// What follows from a position report.
struct Sampled {
    /// Where the song was before this.
    before: u64,
    /// What to pass to [`Engine::record_listen`], once the song counts as heard.
    heard: Option<Listen>,
    /// The session should be saved.
    save: bool,
    /// The song had already ended.
    ended: bool,
}

impl Engine {
    /// Takes in how far `entry` has played. `None` if that is old news, or isn't about the
    /// song that plays.
    ///
    /// The song and whether it belongs to a moment are taken here: by the time the listen
    /// is stored, the queue may have moved on and a moment may have started or ended.
    fn listen(
        &self,
        about: About,
        entry: QueueEntryId,
        position_ms: u64,
        sampled_at_unix_ms: u64,
    ) -> Option<Sampled> {
        let q = lock(&self.inner.queue);
        let current = q.current().filter(|e| e.id == entry)?;
        let mut p = lock(&self.inner.play);
        if !about.holds(&p) || !about.is_newer(&mut p.last_position) {
            return None;
        }
        let ended = self.sample_pace(&mut p, position_ms);
        if p.loading {
            return None;
        }
        let before = std::mem::replace(&mut p.position_ms, position_ms);
        self.music_moves(&mut p, position_ms);
        let save = position_ms.abs_diff(p.saved_position_ms) >= SESSION_SAVE_EVERY_MS;
        let playing = p.state == PlaybackState::Playing;
        let heard_ms = p.heard.sample(playing, position_ms, sampled_at_unix_ms);
        drop(p);
        let heard = heard_ms.map(|ms| (current.clone(), ms, self.heard_in_moment(&q)));
        Some(Sampled {
            before,
            heard,
            save,
            ended,
        })
    }

    fn record_listen(&self, entry: QueueEntry, played_ms: u64, in_moment: bool) {
        // A moment is not the listener's general taste: nothing about it is written down.
        if in_moment {
            self.keep_moment_going();
            return;
        }
        let event = music_library::ListenEvent {
            track: entry.track.id,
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

/// Failures that often clear on their own within seconds. A rate limit doesn't: asking
/// again too soon makes it longer.
fn worth_retrying(e: &Error) -> bool {
    matches!(e, Error::Network { .. } | Error::BlockedByProvider { .. })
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
    pub fn save_session(&self) -> bool {
        let _one = lock(&self.inner.session);
        let (queue, position_ms, finished) = {
            let q = lock(&self.inner.queue);
            let mut p = lock(&self.inner.play);
            p.saved_position_ms = p.position_ms;
            let position_ms = p.resume_at.unwrap_or(p.position_ms);
            (q.clone(), position_ms, p.finished)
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

/// Copies `from` to `to` through a temporary file, so a half-written copy is
/// never mistaken for a saved song. Returns the length, or `None` if the copy's checksum
/// isn't `sha256`.
async fn copy_whole(
    from: &std::path::Path,
    to: &std::path::Path,
    sha256: String,
) -> Result<Option<u64>> {
    let io = |e: std::io::Error| Error::internal(format!("saving the file: {e}"));
    if let Some(dir) = to.parent() {
        tokio::fs::create_dir_all(dir).await.map_err(io)?;
    }
    let part = to.with_extension("part");
    let copied = match tokio::fs::copy(from, &part).await {
        Ok(n) => n,
        // Found damaged just now, by the player.
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(io(e)),
    };
    let copy = part.clone();
    let got = tokio::task::spawn_blocking(move || music_cache::file_sha256(&copy))
        .await
        .map_err(|e| Error::internal(e.to_string()))?
        .map_err(io)?;
    if got != sha256 {
        let _ = tokio::fs::remove_file(&part).await;
        return Ok(None);
    }
    tokio::fs::rename(&part, to).await.map_err(io)?;
    Ok(Some(copied))
}
