//! Songs saved for offline use: where their files live and what is saved with them.
//!
//! * Files go to one folder made for the app (`Music/Xendale` unless the listener picks
//!   another), as normal tagged audio files any player can open. When that folder can't
//!   be written, the song is kept in the app's private folder instead of failing.
//! * The audio is saved first and never waits. The cover, lyrics and credits follow in
//!   the background and go inside the same file; the listener picks which (see
//!   [`Engine::set_download_extra`]).
//! * The compressed audio is never changed: every rewrite is checked against a
//!   fingerprint of the audio before it replaces anything.
//! * A file is deleted only through the `downloads.leftovers` list: it is written there
//!   first, and swept once the player can't need it. A crash in between loses no song and
//!   leaves no stray file.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::SystemTime;

use async_trait::async_trait;
use music_core::{AudioPreference, Error, Feature, Result, Track, TrackId};
use music_library::{DownloadState, DownloadUpdate, ExtraKind, ExtraState, PinReason};
use music_songfile::{Cover, CreditTags, InfoTags, Tags};
use tokio::sync::watch;

use crate::{Engine, Prepared, lock, media, runtime};

const FOLDER_KEY: &str = "downloads.folder";
const EXTRAS_KEY: &str = "downloads.extras";
/// Songs whose file still holds an extra that was turned off.
const REWRITES_KEY: &str = "downloads.rewrites";
const LEFTOVERS_KEY: &str = "downloads.leftovers";
/// Songs whose missing extras are looked up again per start, so a big library doesn't
/// flood the lyrics and credits services.
const RETRIES_PER_START: usize = 50;
/// Covers above this are refused: something is wrong with them.
const MAX_COVER_BYTES: u64 = 10 * 1024 * 1024;
/// Songs with the same name in one folder: "Name", "Name (2)", ...
const MAX_SAME_NAME: usize = 50;

/// Why an extra is missing. Stable codes for the UI.
pub mod missing {
    /// The song was just saved and the extra is on its way.
    pub const WAITING: &str = "waiting";
    /// No service has it for this song.
    pub const NOT_FOUND: &str = "not_found";
    /// The network failed; tried again at the next start.
    pub const TRY_LATER: &str = "try_later";
    /// Lyrics, credits or online lookups are turned off in the app.
    pub const TURNED_OFF: &str = "turned_off";
}

/// The extras this build can save, in the order to show them.
pub const EXTRAS: [ExtraKind; 4] = [
    ExtraKind::Metadata,
    ExtraKind::Artwork,
    ExtraKind::Lyrics,
    ExtraKind::Credits,
];

/// Saved with a song unless the listener chose otherwise.
fn on_by_default(kind: ExtraKind) -> bool {
    matches!(
        kind,
        ExtraKind::Metadata | ExtraKind::Artwork | ExtraKind::Lyrics
    )
}

/// Looks up what a saved song's source doesn't give. The app plugs one in.
///
/// `Ok(None)`: nobody has it. [`Error::Unsupported`]: turned off. Other errors: try later.
#[async_trait]
pub trait SongInfo: Send + Sync {
    /// Plain words, or timed lines in LRC form.
    async fn lyrics(&self, engine: &Engine, track: &Track) -> Result<Option<String>>;
    async fn credits(&self, engine: &Engine, track: &Track) -> Result<Option<CreditTags>>;
}

pub(crate) struct Runtime {
    info: OnceLock<Arc<dyn SongInfo>>,
    /// Held while files or their records change, so two jobs never touch one song.
    files: tokio::sync::Mutex<()>,
    /// One song's extras at a time.
    extras: tokio::sync::Mutex<()>,
    changed: watch::Sender<u64>,
    moving: Mutex<Option<MoveProgress>>,
    /// The last song didn't fit in the chosen folder and was kept privately.
    folder_refused: AtomicBool,
    /// Files whose audio isn't the saved song's any more, as they were when checked, so
    /// listing songs doesn't read them again each time.
    damaged: Mutex<HashMap<PathBuf, (u64, Option<SystemTime>)>>,
}

impl Default for Runtime {
    fn default() -> Self {
        Self {
            info: OnceLock::new(),
            files: Default::default(),
            extras: Default::default(),
            changed: watch::channel(0).0,
            moving: Mutex::default(),
            folder_refused: AtomicBool::new(false),
            damaged: Mutex::default(),
        }
    }
}

impl Runtime {
    fn bump(&self) {
        self.changed.send_modify(|n| *n = n.wrapping_add(1));
    }
}

/// Songs being moved to the folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MoveProgress {
    pub done: usize,
    pub total: usize,
}

/// Everything about downloads that isn't about one song.
#[derive(Debug, Clone, PartialEq)]
pub struct DownloadsStatus {
    /// Short name to show, such as `Music/Xendale`. Never a full path.
    pub folder: String,
    /// False when the last song had to be kept in the app's private folder.
    pub folder_works: bool,
    pub moving: Option<MoveProgress>,
    pub bytes: u64,
    /// Whether each of [`EXTRAS`] is saved with new songs.
    pub extras: Vec<(ExtraKind, bool)>,
}

impl Engine {
    /// Call once when the app starts: moves songs saved by older versions into the
    /// folder, clears leftovers and retries extras that couldn't be reached.
    pub fn start_downloads(&self, info: Arc<dyn SongInfo>) {
        if self.inner.downloads.info.set(info).is_err() || !self.has(Feature::Downloads) {
            return;
        }
        let me = self.clone();
        runtime::spawn(async move {
            me.sweep_leftovers().await;
            me.gather_songs().await;
            me.finish_rewrites().await;
            me.retry_extras().await;
        });
    }

    /// Changes whenever anything about downloads does.
    pub fn downloads_changed(&self) -> watch::Receiver<u64> {
        self.inner.downloads.changed.subscribe()
    }

    pub fn downloads_status(&self) -> DownloadsStatus {
        let d = &self.inner.downloads;
        DownloadsStatus {
            folder: label(&self.download_folder()),
            folder_works: !d.folder_refused.load(SeqCst),
            moving: *lock(&d.moving),
            bytes: self.inner.library.downloads_bytes().unwrap_or(0),
            extras: EXTRAS
                .into_iter()
                .map(|k| (k, self.wants_extra(k)))
                .collect(),
        }
    }

    // ---- the folder ---------------------------------------------------------------

    /// Where new songs are saved.
    pub fn download_folder(&self) -> PathBuf {
        self.inner
            .library
            .setting::<PathBuf>(FOLDER_KEY)
            .ok()
            .flatten()
            .unwrap_or_else(|| self.inner.env.music_root.clone())
    }

    /// Saves songs under `picked` from now on (`None`: the usual folder) and moves the
    /// ones already saved, in the background. Songs get a folder of their own, so
    /// `picked` itself is used only when it is empty or already the app's folder.
    pub async fn set_download_folder(&self, picked: Option<PathBuf>) -> Result<()> {
        let usual = self.inner.env.music_root.clone();
        let now = self.download_folder();
        let folder = match picked {
            None => usual,
            Some(p) if p == now || p == usual || p.file_name() == usual.file_name() => p,
            Some(p) => {
                let empty = std::fs::read_dir(&p).is_ok_and(|mut d| d.next().is_none());
                match usual.file_name() {
                    Some(name) if !empty => p.join(name),
                    _ => p,
                }
            }
        };
        let probe = folder.clone();
        blocking(move || try_folder(&probe)).await.map_err(|e| {
            tracing::warn!(error = %e, "the picked download folder can't be written");
            Error::invalid("Songs can't be saved in that folder. Pick one inside Music.")
        })?;
        self.inner.library.set_setting(FOLDER_KEY, &folder)?;
        self.inner.downloads.folder_refused.store(false, SeqCst);
        self.inner.downloads.bump();
        let me = self.clone();
        runtime::spawn(async move { me.gather_songs().await });
        Ok(())
    }

    /// Moves every saved song that is somewhere else into the current folder.
    async fn gather_songs(&self) {
        let mut ids = self.saved_tracks();
        ids.retain(|id| self.is_elsewhere(id));
        if ids.is_empty() {
            return;
        }
        let d = &self.inner.downloads;
        let total = ids.len();
        for (done, id) in ids.into_iter().enumerate() {
            *lock(&d.moving) = Some(MoveProgress { done, total });
            d.bump();
            match self.move_song(&id).await {
                Ok(true) => self.add_extras_if_new(&id).await,
                // The folder can't be written: don't try every other song too.
                Ok(false) if d.folder_refused.load(SeqCst) => break,
                Ok(false) => {}
                Err(e) => tracing::warn!(error = %e, "a saved song stays where it was"),
            }
        }
        *lock(&d.moving) = None;
        d.bump();
        self.sweep_leftovers().await;
    }

    fn is_elsewhere(&self, id: &TrackId) -> bool {
        let folder = self.download_folder();
        self.saved_file(id)
            .is_some_and(|p| p.parent() != Some(folder.as_path()))
    }

    /// Returns whether the song's file moved.
    async fn move_song(&self, id: &TrackId) -> Result<bool> {
        let track = self.track(id).await?;
        let _files = self.inner.downloads.files.lock().await;
        // The folder or the song may have changed while this waited.
        if !self.is_elsewhere(id) {
            return Ok(false);
        }
        let Some(old) = self.saved_file(id) else {
            return Ok(false);
        };
        let (new, bytes, audio) = self.publish(&old, &track).await?;
        if new.parent() == old.parent() {
            // Refused by the folder and kept privately, where it already was.
            blocking(move || Ok(std::fs::remove_file(new)?)).await?;
            return Ok(false);
        }
        self.add_leftover(&old)?;
        self.inner
            .library
            .move_download(id, &new.to_string_lossy(), bytes)?;
        self.remember_audio(id, audio);
        Ok(true)
    }

    // ---- one song -----------------------------------------------------------------

    /// Saves `id` for offline use and returns the saved file. Shares the transfer with
    /// playback when the track is playing. The transfer keeps running in the background
    /// if the caller stops waiting or playback moves on.
    ///
    /// It always asks for the best audio, whatever playback is set to.
    pub async fn save(&self, id: &TrackId) -> Result<PathBuf> {
        if let Some(path) = self.saved_file(id) {
            self.inner
                .library
                .pin(&self.track(id).await?, &PinReason::Manual)?;
            return Ok(path);
        }
        if !self.has(Feature::Downloads) {
            return Err(Error::unsupported("saving songs"));
        }
        self.may_save_now()?;
        let track = self.track(id).await?;
        let pref = AudioPreference::default();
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
        let me = self.clone();
        let cached = tokio::spawn(async move {
            // Wi-Fi may drop halfway: what is here already stays for the next try.
            let saved = asset.save_while(|| me.may_save_now().is_ok()).await;
            match saved {
                Ok(Some(path)) => Ok(path),
                Ok(None) => Err(Error::NeedsWifi),
                Err(e) => Err(me.may_save_now().err().unwrap_or(media::cache_error(e))),
            }
        })
        .await
        .map_err(|e| Error::internal(e.to_string()))??;

        let d = &self.inner.downloads;
        let path = {
            let _files = d.files.lock().await;
            // Asked for twice at once: the first one saved it.
            if let Some(path) = self.saved_file(id) {
                return Ok(path);
            }
            let (path, bytes, audio) = self.publish(&cached, &track).await?;
            let library = &self.inner.library;
            library.pin(&track, &PinReason::Manual)?;
            library.update_download(
                id,
                &DownloadUpdate {
                    state: DownloadState::Ready,
                    path: Some(path.to_string_lossy().into_owned()),
                    bytes,
                    format: Some(format),
                    failure: None,
                    // The cache checked length and checksum before publishing, and
                    // `publish` checked the audio again.
                    verified: true,
                },
            )?;
            self.remember_audio(id, audio);
            self.plan_extras(id)?;
            path
        };
        d.bump();
        let (me, id) = (self.clone(), id.clone());
        runtime::spawn(async move { me.add_extras(&id, false).await });
        Ok(path)
    }

    /// Stops keeping `id` for its own sake. Its file goes too, unless a saved playlist
    /// still needs it.
    pub async fn unsave(&self, id: &TrackId) -> Result<()> {
        let library = &self.inner.library;
        let _files = self.inner.downloads.files.lock().await;
        if !library.unpin(id, &PinReason::Manual)? {
            return Ok(());
        }
        if let Some(path) = library.download(id)?.and_then(|d| d.path) {
            self.add_leftover(Path::new(&path))?;
        }
        if let Some(cover) = self.saved_cover(id) {
            self.add_leftover(&cover)?;
        }
        library.remove_download(id)?;
        drop(_files);
        self.sweep_leftovers().await;
        self.inner.downloads.bump();
        Ok(())
    }

    /// Every saved song whose file is still there, newest first.
    pub fn saved_tracks(&self) -> Vec<TrackId> {
        let mut ids = self.inner.library.offline_library().unwrap_or_else(|e| {
            tracing::warn!(error = %e, "couldn't list saved songs");
            Vec::new()
        });
        // The folder is the listener's too: they may have deleted songs there.
        ids.retain(|id| self.saved_file(id).is_some());
        ids
    }

    /// The saved copy of `id`, if it is ready and still whole on disk. The folder is
    /// shared, so another app may have edited the file's tags: a file of another size
    /// still counts while its audio is the same.
    pub(crate) fn saved_file(&self, id: &TrackId) -> Option<PathBuf> {
        let d = self.inner.library.download(id).ok()??;
        if d.state != DownloadState::Ready {
            return None;
        }
        let path = PathBuf::from(d.path?);
        let now = std::fs::metadata(&path).ok().filter(|m| m.is_file())?;
        if now.len() == d.bytes || self.accept_edited(id, &path, &now) {
            Some(path)
        } else {
            None
        }
    }

    /// Whether the file at `path`, which changed size, still has the audio of `id`.
    fn accept_edited(&self, id: &TrackId, path: &Path, now: &std::fs::Metadata) -> bool {
        let library = &self.inner.library;
        let seen = (now.len(), now.modified().ok());
        if lock(&self.inner.downloads.damaged).get(path) == Some(&seen) {
            return false;
        }
        let Ok(Some(audio)) = library.download_audio(id) else {
            return false;
        };
        if music_songfile::audio_digest(path).is_ok_and(|d| d == audio) {
            if let Err(e) = library.resize_download(id, &path.to_string_lossy(), now.len()) {
                tracing::warn!(error = %e, "couldn't note an edited song's size");
            }
            return true;
        }
        lock(&self.inner.downloads.damaged).insert(path.to_owned(), seen);
        false
    }

    fn remember_audio(&self, id: &TrackId, audio: Option<[u8; 32]>) {
        let Some(audio) = audio else { return };
        if let Err(e) = self.inner.library.set_download_audio(id, &audio) {
            tracing::warn!(error = %e, "couldn't note a saved song's fingerprint");
        }
    }

    /// The cover saved with `id`, for showing it with no network.
    pub fn saved_cover(&self, id: &TrackId) -> Option<PathBuf> {
        ["jpg", "png"]
            .into_iter()
            .map(|ext| self.cover_path(id, ext))
            .find(|p| p.is_file())
    }

    fn cover_path(&self, id: &TrackId, ext: &str) -> PathBuf {
        let dir = self.inner.env.data_dir.join("covers");
        dir.join(format!("{}.{ext}", safe_id(id)))
    }

    /// Puts a finished audio file into the folder under a readable name, with the
    /// song's info inside when it is a kind that takes tags. Never touches `from`.
    /// Returns the file, its size and its audio's fingerprint.
    /// Call with the `files` lock held.
    async fn publish(
        &self,
        from: &Path,
        track: &Track,
    ) -> Result<(PathBuf, u64, Option<[u8; 32]>)> {
        let folder = self.download_folder();
        let private = self.inner.env.data_dir.join("offline");
        let work_dir = self.inner.env.data_dir.join("saving");
        // Songs from the cache are new; others already hold what they should.
        let fresh = from.starts_with(&self.inner.env.cache_dir);
        let from = from.to_owned();
        let id = safe_id(&track.id);
        let name = music_songfile::file_name(&track.artist_line(), &track.title);
        let tags = Tags {
            info: self
                .song_wants(&track.id, ExtraKind::Metadata)
                .then(|| info_tags(track)),
            ..Tags::default()
        };
        let (path, bytes, refused, audio) = blocking(move || {
            let ext = extension(&from);
            std::fs::create_dir_all(&work_dir)?;
            let made = if ext == "webm" {
                let work = work_dir.join(format!("{id}.opus"));
                match retag(&from, &work, Some(&tags)) {
                    Ok(()) => Some(work),
                    Err(e) => {
                        let _ = std::fs::remove_file(&work);
                        tracing::warn!(error = %e, "kept a song as it came");
                        None
                    }
                }
            } else {
                let work = work_dir.join(format!("{id}.{ext}"));
                let tags = (fresh && ext == "m4a").then_some(&tags);
                match retag(&from, &work, tags) {
                    Ok(()) => {}
                    Err(_) => copy_whole(&from, &work)?,
                }
                Some(work)
            };
            let result = match &made {
                // Android refuses `.webm` among music, so a song that couldn't be
                // repackaged stays private.
                None => place(&from, &private, &id, &ext).map(|(p, n)| (p, n, false)),
                Some(work) => match place(work, &folder, &name, &extension(work)) {
                    Ok((p, n)) => Ok((p, n, false)),
                    Err(e) if e.kind() == std::io::ErrorKind::StorageFull => Err(e),
                    Err(e) => {
                        tracing::warn!(error = %e, "the download folder refused a song");
                        place(work, &private, &id, &extension(work)).map(|(p, n)| (p, n, true))
                    }
                },
            };
            if let Some(work) = made {
                let _ = std::fs::remove_file(work);
            }
            let (path, bytes, refused) = result?;
            let audio = music_songfile::audio_digest(&path).ok();
            Ok((path, bytes, refused, audio))
        })
        .await?;
        self.inner.downloads.folder_refused.store(refused, SeqCst);
        Ok((path, bytes, audio))
    }

    // ---- extras -------------------------------------------------------------------

    fn extra_choices(&self) -> BTreeMap<String, bool> {
        self.inner
            .library
            .setting(EXTRAS_KEY)
            .ok()
            .flatten()
            .unwrap_or_default()
    }

    /// Whether `kind` is saved with new songs.
    pub fn wants_extra(&self, kind: ExtraKind) -> bool {
        EXTRAS.contains(&kind)
            && self
                .extra_choices()
                .get(kind.as_str())
                .copied()
                .unwrap_or_else(|| on_by_default(kind))
    }

    /// Chooses whether `kind` is saved with new songs. With `apply_to_existing`, songs
    /// already saved get it or lose it too, in the background.
    pub async fn set_download_extra(
        &self,
        kind: ExtraKind,
        on: bool,
        apply_to_existing: bool,
    ) -> Result<()> {
        if !EXTRAS.contains(&kind) {
            return Err(Error::unsupported("saving this extra"));
        }
        let mut choices = self.extra_choices();
        choices.insert(kind.as_str().to_owned(), on);
        self.inner.library.set_setting(EXTRAS_KEY, &choices)?;
        if apply_to_existing {
            let ids = self.saved_tracks();
            // Not while a song's file is being written with the old choice.
            let files = self.inner.downloads.files.lock().await;
            if !on {
                let mut all = self.rewrites();
                all.extend(ids.iter().cloned());
                self.inner.library.set_setting(REWRITES_KEY, &all)?;
            }
            for id in &ids {
                // A song that has it already is left alone.
                if on && self.has_extra(id, kind) {
                    continue;
                }
                self.record(id, kind, if on { waiting() } else { ExtraState::Off })?;
            }
            drop(files);
            let me = self.clone();
            runtime::spawn(async move {
                for id in ids {
                    if !on || !me.has_extra(&id, kind) {
                        me.add_extras(&id, true).await;
                    }
                }
            });
        }
        self.inner.downloads.bump();
        Ok(())
    }

    /// What was saved with a song, or why not. Empty when the song isn't saved.
    pub fn saved_extras(&self, id: &TrackId) -> Vec<(ExtraKind, ExtraState)> {
        let all = self.inner.library.extras(id).unwrap_or_default();
        EXTRAS
            .into_iter()
            .filter_map(|k| all.iter().find(|(kind, _)| *kind == k).cloned())
            .collect()
    }

    fn has_extra(&self, id: &TrackId, kind: ExtraKind) -> bool {
        self.saved_extras(id)
            .iter()
            .any(|(k, s)| *k == kind && matches!(s, ExtraState::Ready { .. }))
    }

    /// What this song should have: its own record, or today's choice for a new song.
    fn song_wants(&self, id: &TrackId, kind: ExtraKind) -> bool {
        self.saved_extras(id)
            .iter()
            .find(|(k, _)| *k == kind)
            .map_or_else(|| self.wants_extra(kind), |(_, s)| *s != ExtraState::Off)
    }

    fn record(&self, id: &TrackId, kind: ExtraKind, state: ExtraState) -> Result<()> {
        self.inner.library.set_extra(id, kind, &state)
    }

    /// Notes what a newly saved song is still to get.
    fn plan_extras(&self, id: &TrackId) -> Result<()> {
        for kind in EXTRAS {
            let state = if self.wants_extra(kind) {
                waiting()
            } else {
                ExtraState::Off
            };
            self.record(id, kind, state)?;
        }
        Ok(())
    }

    /// Songs saved by 0.1.0 have audio only: give them what a new song gets.
    async fn add_extras_if_new(&self, id: &TrackId) {
        if self.saved_extras(id).is_empty() && self.plan_extras(id).is_ok() {
            self.add_extras(id, false).await;
        }
    }

    fn rewrites(&self) -> BTreeSet<TrackId> {
        self.inner
            .library
            .setting(REWRITES_KEY)
            .ok()
            .flatten()
            .unwrap_or_default()
    }

    /// Takes turned-off extras out of the songs that still have them because the app
    /// closed or the file couldn't be written.
    async fn finish_rewrites(&self) {
        for id in self.rewrites() {
            self.add_extras(&id, true).await;
        }
    }

    /// Call with the `files` lock held.
    fn rewrite_done(&self, id: &TrackId) -> Result<()> {
        let mut all = self.rewrites();
        if all.remove(id) {
            self.inner.library.set_setting(REWRITES_KEY, &all)?;
        }
        Ok(())
    }

    async fn retry_extras(&self) {
        let again = [missing::WAITING, missing::TRY_LATER, missing::TURNED_OFF];
        let ids: Vec<_> = self
            .saved_tracks()
            .into_iter()
            .filter(|id| {
                self.saved_extras(id).iter().any(|(_, s)| {
                    matches!(s, ExtraState::Missing { reason } if again.contains(&reason.as_str()))
                })
            })
            .take(RETRIES_PER_START)
            .collect();
        for id in ids {
            self.add_extras(&id, false).await;
        }
    }

    /// Fetches the extras `id` should have and writes them into its file. `force`
    /// rewrites the file even when nothing new came, to take an extra out.
    async fn add_extras(&self, id: &TrackId, force: bool) {
        let _one = self.inner.downloads.extras.lock().await;
        if let Err(e) = self.try_add_extras(id, force).await {
            tracing::warn!(error = %e, "couldn't add a saved song's extras");
        }
        self.inner.downloads.bump();
    }

    async fn try_add_extras(&self, id: &TrackId, force: bool) -> Result<()> {
        if self.saved_file(id).is_none() {
            let _files = self.inner.downloads.files.lock().await;
            return self.rewrite_done(id);
        }
        let track = self.track(id).await?;
        let want = |k| self.song_wants(id, k);
        let (mut cover, mut lyrics, mut credits) = tokio::join!(
            maybe(want(ExtraKind::Artwork), self.fetch_cover(&track)),
            maybe(want(ExtraKind::Lyrics), async {
                self.song_info()?.lyrics(self, &track).await
            }),
            maybe(want(ExtraKind::Credits), async {
                let found = self.song_info()?.credits(self, &track).await?;
                Ok(found.filter(|c| !c.is_empty()))
            }),
        );

        let _files = self.inner.downloads.files.lock().await;
        // Removed or moved while this was looking things up.
        let Some(path) = self.saved_file(id) else {
            return Ok(());
        };
        let info = want(ExtraKind::Metadata).then(|| info_tags(&track));
        let before = self.saved_extras(id);
        // The choice may have changed during the lookups.
        cover = cover.filter(|_| want(ExtraKind::Artwork));
        lyrics = lyrics.filter(|_| want(ExtraKind::Lyrics));
        credits = credits.filter(|_| want(ExtraKind::Credits));
        // What the file already holds and can't be looked up right now is kept: writing
        // the file again would lose it.
        let had = |k| self.has_extra(id, k);
        let keep_cover = had(ExtraKind::Artwork) && !matches!(cover, None | Some(Ok(Some(_))));
        let keep_lyrics = had(ExtraKind::Lyrics) && !matches!(lyrics, None | Some(Ok(Some(_))));
        let keep_credits = had(ExtraKind::Credits) && !matches!(credits, None | Some(Ok(Some(_))));
        if keep_cover || keep_lyrics || keep_credits {
            let from = path.clone();
            let held = blocking(move || {
                music_songfile::read_tags(&from).map_err(|e| Error::internal(e.to_string()))
            })
            .await?;
            if keep_cover && held.cover.is_some() {
                cover = Some(Ok(held.cover));
            }
            if keep_lyrics && held.lyrics.is_some() {
                lyrics = Some(Ok(held.lyrics));
            }
            if keep_credits && held.credits.is_some() {
                credits = Some(Ok(held.credits));
            }
        }
        let states = [
            (
                ExtraKind::Metadata,
                match &info {
                    Some(i) => ExtraState::Ready {
                        bytes: (i.title.len() + i.artist.len()) as u64,
                    },
                    None => ExtraState::Off,
                },
            ),
            (
                ExtraKind::Artwork,
                state_of(&cover, |c| c.data().len() as u64),
            ),
            (ExtraKind::Lyrics, state_of(&lyrics, |l| l.len() as u64)),
            (
                ExtraKind::Credits,
                state_of(&credits, |c| {
                    [&c.singers, &c.composers, &c.lyricists, &c.others]
                        .into_iter()
                        .flatten()
                        .map(|s| s.len() as u64)
                        .sum()
                }),
            ),
        ];
        let changed = states.iter().any(|(k, s)| {
            matches!(s, ExtraState::Ready { .. }) && !before.contains(&(*k, s.clone()))
        });
        let taggable = matches!(extension(&path).as_str(), "opus" | "m4a");

        match cover
            .as_ref()
            .map(|c| c.as_ref().ok().and_then(Option::as_ref))
        {
            Some(Some(c)) => {
                let (to, data) = (self.cover_path(id, c.extension()), c.data().to_vec());
                if !to.is_file() {
                    blocking(move || Ok(write_whole(&to, &data)?)).await?;
                }
            }
            Some(None) => {}
            None => {
                if let Some(old) = self.saved_cover(id) {
                    blocking(move || Ok(std::fs::remove_file(old)?)).await?;
                }
            }
        }
        if taggable && (changed || force) {
            let tags = Tags {
                info,
                cover: found(cover),
                lyrics: found(lyrics),
                credits: found(credits),
            };
            let work_dir = self.inner.env.data_dir.join("saving");
            let work = work_dir.join(format!("{}-tags.{}", safe_id(id), extension(&path)));
            let to = path.clone();
            let bytes = blocking(move || {
                std::fs::create_dir_all(&work_dir)?;
                let done = retag(&to, &work, Some(&tags)).and_then(|()| Ok(replace(&work, &to)?));
                let _ = std::fs::remove_file(&work);
                done
            })
            .await?;
            self.inner
                .library
                .move_download(id, &path.to_string_lossy(), bytes)?;
        }
        for (kind, state) in states {
            // Turned on during the lookups: it is on its way in a job of its own.
            if state == ExtraState::Off && want(kind) {
                continue;
            }
            self.record(id, kind, state)?;
        }
        self.rewrite_done(id)
    }

    fn song_info(&self) -> Result<Arc<dyn SongInfo>> {
        let info = self.inner.downloads.info.get().cloned();
        info.ok_or_else(|| Error::unsupported("song info"))
    }

    /// The song's cover: the saved one, or the largest its source offers.
    async fn fetch_cover(&self, track: &Track) -> Result<Option<Cover>> {
        if let Some(path) = self.saved_cover(&track.id) {
            return Ok(Cover::new(tokio::fs::read(path).await?));
        }
        let Some(url) = music_core::artwork::cover_url(&track.artwork) else {
            return Ok(None);
        };
        let network = |e: reqwest::Error| Error::Network {
            message: e.without_url().to_string(),
        };
        let mut reply = music_cache::http_client()
            .get(&url)
            .send()
            .await
            .map_err(network)?;
        if reply.status() == reqwest::StatusCode::NOT_FOUND {
            return Ok(None);
        }
        if !reply.status().is_success() {
            return Err(Error::Network {
                message: format!("cover: HTTP {}", reply.status().as_u16()),
            });
        }
        let mut data = Vec::new();
        while let Some(chunk) = reply.chunk().await.map_err(network)? {
            data.extend_from_slice(&chunk);
            if data.len() as u64 > MAX_COVER_BYTES {
                return Ok(None);
            }
        }
        Ok(Cover::new(data))
    }

    // ---- deleting -----------------------------------------------------------------

    fn leftovers(&self) -> BTreeSet<PathBuf> {
        self.inner
            .library
            .setting(LEFTOVERS_KEY)
            .ok()
            .flatten()
            .unwrap_or_default()
    }

    fn add_leftover(&self, path: &Path) -> Result<()> {
        let mut all = self.leftovers();
        all.insert(path.to_owned());
        self.inner.library.set_setting(LEFTOVERS_KEY, &all)
    }

    /// Deletes the files nothing needs any more. One that is up next waits for the
    /// next sweep.
    async fn sweep_leftovers(&self) {
        let _files = self.inner.downloads.files.lock().await;
        let all = self.leftovers();
        if all.is_empty() {
            return;
        }
        let needed = match self.inner.library.download_paths() {
            Ok(p) => p.into_iter().map(PathBuf::from).collect::<BTreeSet<_>>(),
            Err(e) => return tracing::warn!(error = %e, "leftover files stay for now"),
        };
        let up_next = self.file_up_next();
        let kept: BTreeSet<PathBuf> = all
            .iter()
            .filter(|p| !needed.contains(*p))
            .filter(|p| {
                up_next.as_ref() == Some(*p)
                    || match std::fs::remove_file(p) {
                        Ok(()) => false,
                        Err(e) => e.kind() != std::io::ErrorKind::NotFound,
                    }
            })
            .cloned()
            .collect();
        if kept != all
            && let Err(e) = self.inner.library.set_setting(LEFTOVERS_KEY, &kept)
        {
            tracing::warn!(error = %e, "couldn't update the leftover files");
        }
    }

    /// The saved file the player may open by itself for the next song. The one playing
    /// is already open, so deleting it doesn't stop it.
    fn file_up_next(&self) -> Option<PathBuf> {
        match &lock(&self.inner.preload).ready {
            Some(Prepared::Saved(p)) => Some(p.clone()),
            _ => None,
        }
    }
}

fn waiting() -> ExtraState {
    ExtraState::Missing {
        reason: missing::WAITING.into(),
    }
}

/// Runs the lookup only when it is wanted. `None` means it wasn't.
async fn maybe<T>(
    wanted: bool,
    lookup: impl Future<Output = Result<Option<T>>>,
) -> Option<Result<Option<T>>> {
    if wanted { Some(lookup.await) } else { None }
}

fn found<T>(looked: Option<Result<Option<T>>>) -> Option<T> {
    looked.and_then(Result::ok).flatten()
}

fn state_of<T>(looked: &Option<Result<Option<T>>>, bytes: impl Fn(&T) -> u64) -> ExtraState {
    let missing = |reason: &str| ExtraState::Missing {
        reason: reason.into(),
    };
    match looked {
        None => ExtraState::Off,
        Some(Ok(Some(v))) => ExtraState::Ready { bytes: bytes(v) },
        Some(Ok(None)) => missing(missing::NOT_FOUND),
        Some(Err(Error::Unsupported { .. })) => missing(missing::TURNED_OFF),
        Some(Err(_)) => missing(missing::TRY_LATER),
    }
}

fn info_tags(t: &Track) -> InfoTags {
    InfoTags {
        title: t.title.clone(),
        artist: t.artist_line(),
        album: t.album.as_ref().map(|a| a.title.clone()),
        year: t.year,
        track_number: t.track_number,
    }
}

/// The ID made safe for any file system.
fn safe_id(id: &TrackId) -> String {
    id.to_string()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

fn extension(p: &Path) -> String {
    p.extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default()
}

/// `Music/Xendale` for `/storage/emulated/0/Music/Xendale`; elsewhere the last two names.
fn label(folder: &Path) -> String {
    let short = folder
        .strip_prefix("/storage/emulated/0")
        .map(Path::to_owned)
        .unwrap_or_else(|_| {
            let names: Vec<_> = folder.iter().collect();
            names[names.len().saturating_sub(2)..].iter().collect()
        });
    short.to_string_lossy().replace('\\', "/")
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T> + Send + 'static) -> Result<T> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|e| Error::internal(e.to_string()))?
}

/// Makes `to` from `from`: WebM becomes Ogg Opus, `tags` (if any) replace the file's
/// own. Fails, leaving `from` alone, unless the audio is exactly the same.
fn retag(from: &Path, to: &Path, tags: Option<&Tags>) -> Result<()> {
    let bad = |e: music_songfile::Error| Error::internal(e.to_string());
    if extension(from) == "webm" {
        music_songfile::webm_to_opus(from, to).map_err(bad)?;
    } else {
        copy_whole(from, to)?;
    }
    if let Some(tags) = tags {
        music_songfile::write_tags(to, tags).map_err(bad)?;
    }
    let (a, b) = (
        music_songfile::audio_digest(from).map_err(bad)?,
        music_songfile::audio_digest(to).map_err(bad)?,
    );
    if a != b {
        return Err(Error::internal("the audio came out different"));
    }
    Ok(())
}

/// Copies `from` into `dir` as `name.ext`, or `name (2).ext` when that is taken.
fn place(from: &Path, dir: &Path, name: &str, ext: &str) -> std::io::Result<(PathBuf, u64)> {
    std::fs::create_dir_all(dir)?;
    let mut last = std::io::Error::from(std::io::ErrorKind::AlreadyExists);
    for n in 1..=MAX_SAME_NAME {
        let stem = if n == 1 {
            name.to_owned()
        } else {
            format!("{name} ({n})")
        };
        let to = dir.join(format!("{stem}.{ext}"));
        if to.exists() {
            continue;
        }
        match replace(from, &to) {
            Ok(bytes) => return Ok((to, bytes)),
            Err(e) if e.kind() == std::io::ErrorKind::StorageFull => return Err(e),
            // After a reinstall, Android hides files the old install made but still
            // refuses their names: try the next one.
            Err(e) => last = e,
        }
    }
    Err(last)
}

/// Copies `from` over `to` in one step: `to` is never half written.
fn replace(from: &Path, to: &Path) -> std::io::Result<u64> {
    // Android checks the extension, so the temporary file needs an audio one too.
    let part = to.with_extension(format!("part.{}", extension(to)));
    let done = copy_whole(from, &part).and_then(|()| {
        let bytes = std::fs::metadata(&part)?.len();
        std::fs::rename(&part, to)?;
        Ok(bytes)
    });
    if done.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    done
}

fn copy_whole(from: &Path, to: &Path) -> std::io::Result<()> {
    let copied = std::fs::copy(from, to)?;
    if copied != std::fs::metadata(from)?.len() {
        return Err(std::io::Error::other("the copy came out short"));
    }
    std::fs::File::options().write(true).open(to)?.sync_all()
}

fn write_whole(to: &Path, data: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = to.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let part = to.with_extension("part");
    std::fs::write(&part, data)?;
    std::fs::rename(&part, to)
}

/// Whether songs can be saved in `folder`, by saving one byte there.
fn try_folder(folder: &Path) -> Result<()> {
    std::fs::create_dir_all(folder)?;
    let probe = folder.join("xendale-check.opus");
    let renamed = folder.join("xendale-check-2.opus");
    std::fs::write(&probe, b"x")?;
    std::fs::rename(&probe, &renamed)?;
    std::fs::remove_file(&renamed)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_never_show_a_full_path() {
        let l = |p: &str| label(Path::new(p));
        assert_eq!(l("/storage/emulated/0/Music/Xendale"), "Music/Xendale");
        assert_eq!(l("/Users/someone/Music/Xendale"), "Music/Xendale");
        assert_eq!(l("/x"), "/x");
    }
}
