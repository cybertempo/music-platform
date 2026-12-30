//! [`MusicSource`] for the listener's own music folders.
//!
//! * Read-only: it never writes, moves or deletes the listener's files.
//! * Track ids do not depend on the file's path: the local id is a fingerprint of the
//!   file's size, first 64 KiB and last 64 KiB, so moving or renaming a file keeps its
//!   id (and so its likes, marks and playlist entries). Editing the tags changes the
//!   fingerprint; the library layer reconciles that by path on rescan.
//! * Scans skip hidden files and folders and do not follow symbolic links (no loops).
//! * Embedded artwork is copied to the engine's cache folder and referenced as `file://`;
//!   the UI only ever receives opaque handles for it.

#![cfg_attr(test, allow(clippy::unwrap_used))]

use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, RwLock};

use async_trait::async_trait;
use lofty::file::{AudioFile, TaggedFileExt};
use lofty::tag::{Accessor, ItemKey, Tag};
use music_core::{
    AlbumRef, ArtistRef, Artwork, AudioCodec, AudioPreference, Availability, Container, Error,
    FetchStrategy, Lyrics, LyricsBody, MusicSource, Page, ResolvedStream, Result, SearchItem,
    SearchKind, SearchQuery, SourceCapabilities, SourceId, StreamResolver, Track, TrackId,
};
use sha2::{Digest, Sha256};

/// File extensions read as audio: the formats both the tag reader and the player handle.
pub const AUDIO_EXTENSIONS: [&str; 9] = [
    "mp3", "flac", "m4a", "aac", "ogg", "opus", "wav", "aiff", "aif",
];

const EDGE_BYTES: u64 = 64 * 1024;

#[derive(Debug, Clone)]
struct Entry {
    path: PathBuf,
    track: Track,
    lyrics: Option<String>,
    /// Lower-cased title, artists, album, file name: what search matches against.
    haystack: String,
}

#[derive(Debug, Default)]
struct Index {
    entries: HashMap<TrackId, Entry>,
    /// In scan order, for stable search results.
    order: Vec<TrackId>,
}

impl Entry {
    fn new(path: &Path, track: Track, lyrics: Option<String>) -> Self {
        let haystack = [
            track.title.as_str(),
            &track.artist_line(),
            track.album.as_ref().map_or("", |a| a.title.as_str()),
            path.file_name().and_then(|n| n.to_str()).unwrap_or(""),
        ]
        .join(" ")
        .to_lowercase();
        Self {
            path: path.to_path_buf(),
            track,
            lyrics,
            haystack,
        }
    }
}

impl Index {
    /// Puts what is at `path` now in the place of `old`.
    fn replace(&mut self, old: &TrackId, path: &Path, new: Option<(Track, Option<String>)>) {
        self.entries.remove(old);
        let at = self.order.iter().position(|id| id == old);
        self.order.retain(|id| id != old);
        if let Some((track, lyrics)) = new
            && !self.entries.contains_key(&track.id)
        {
            let at = at.unwrap_or(self.order.len());
            self.order.insert(at, track.id.clone());
            self.entries
                .insert(track.id.clone(), Entry::new(path, track, lyrics));
        }
    }
}

/// What a scan found.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ScanReport {
    pub tracks: usize,
    /// Audio files that could not be read (corrupt, unsupported, permission denied).
    pub unreadable: usize,
    /// Roots that were missing or not folders.
    pub missing_roots: usize,
}

/// A scan in progress: files read out of files found.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ScanProgress {
    pub done: usize,
    pub total: usize,
}

/// What one folder holds after the last scan.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FolderStats {
    pub tracks: usize,
    pub unreadable: usize,
    /// The folder was missing or not a folder at the last scan.
    pub missing: bool,
}

#[derive(Default)]
struct Progress {
    scanning: AtomicBool,
    done: AtomicUsize,
    total: AtomicUsize,
}

pub struct LocalSource {
    id: SourceId,
    roots: RwLock<Vec<PathBuf>>,
    art_dir: PathBuf,
    excluded: Vec<PathBuf>,
    index: Arc<RwLock<Index>>,
    missing: Arc<RwLock<usize>>,
    stats: RwLock<HashMap<PathBuf, FolderStats>>,
    progress: Arc<Progress>,
    /// One scan at a time; a second request waits and then scans the latest roots.
    scan_lock: tokio::sync::Mutex<()>,
}

impl LocalSource {
    /// `art_dir` is the engine's cache folder for extracted artwork.
    pub fn new(roots: Vec<PathBuf>, art_dir: PathBuf) -> Result<Self> {
        Ok(Self {
            id: SourceId::new("local")?,
            roots: RwLock::new(roots),
            art_dir,
            excluded: Vec::new(),
            index: Arc::default(),
            missing: Arc::default(),
            stats: RwLock::default(),
            progress: Arc::default(),
            scan_lock: tokio::sync::Mutex::new(()),
        })
    }

    /// The folders scanned, in order.
    pub fn roots(&self) -> Vec<PathBuf> {
        self.roots.read().map(|r| r.clone()).unwrap_or_default()
    }

    /// Replaces the folders. Takes effect at the next [`LocalSource::rescan`].
    pub fn set_roots(&self, roots: Vec<PathBuf>) {
        if let Ok(mut r) = self.roots.write() {
            *r = roots;
        }
    }

    /// `Some` while a scan runs.
    pub fn scan_progress(&self) -> Option<ScanProgress> {
        let p = &self.progress;
        p.scanning.load(Ordering::SeqCst).then(|| ScanProgress {
            done: p.done.load(Ordering::SeqCst),
            total: p.total.load(Ordering::SeqCst),
        })
    }

    /// Per-folder results of the last scan; folders not scanned yet are absent.
    pub fn folder_stats(&self) -> HashMap<PathBuf, FolderStats> {
        self.stats.read().map(|s| s.clone()).unwrap_or_default()
    }

    /// Folders inside the roots to leave out, such as the app's own downloads folder,
    /// whose songs the library already lists as saved.
    pub fn excluding(mut self, folders: Vec<PathBuf>) -> Self {
        self.excluded = folders;
        self
    }

    /// Rescans every root on a blocking thread and replaces the index.
    pub async fn rescan(&self) -> Result<ScanReport> {
        let _one = self.scan_lock.lock().await;
        let roots = self.roots();
        let art_dir = self.art_dir.clone();
        let excluded = self.excluded.clone();
        let source = self.id.clone();
        let progress = Arc::clone(&self.progress);
        progress.done.store(0, Ordering::SeqCst);
        progress.total.store(0, Ordering::SeqCst);
        progress.scanning.store(true, Ordering::SeqCst);
        let result = tokio::task::spawn_blocking(move || {
            scan(&source, &roots, &excluded, &art_dir, &progress)
        })
        .await;
        self.progress.scanning.store(false, Ordering::SeqCst);
        let (index, report, stats) = result.map_err(|e| Error::Internal {
            message: format!("scan task failed: {e}"),
        })?;
        *self.index.write().map_err(|_| poisoned())? = index;
        *self.missing.write().map_err(|_| poisoned())? = report.missing_roots;
        *self.stats.write().map_err(|_| poisoned())? = stats;
        Ok(report)
    }

    /// The file behind a track, for the engine to open as a [`music_core::StreamLocation::File`].
    /// Never passed to the UI.
    pub fn path_of(&self, id: &TrackId) -> Option<PathBuf> {
        let index = self.index.read().ok()?;
        index.entries.get(id).map(|e| e.path.clone())
    }

    /// Every indexed song, sorted by title then artist, for the Local files list.
    pub fn tracks(&self) -> Vec<Track> {
        let Ok(index) = self.index.read() else {
            return Vec::new();
        };
        let mut out: Vec<Track> = index
            .order
            .iter()
            .filter_map(|id| index.entries.get(id).map(|e| e.track.clone()))
            .collect();
        drop(index);
        let key = |t: &Track| {
            (
                t.title.to_lowercase(),
                t.artists
                    .first()
                    .map(|a| a.name.to_lowercase())
                    .unwrap_or_default(),
            )
        };
        out.sort_by_cached_key(key);
        out
    }

    pub fn track_count(&self) -> usize {
        self.index.read().map(|i| i.order.len()).unwrap_or(0)
    }

    /// The [`StreamResolver`] for this source's tracks. It shares the index, so it
    /// sees every rescan.
    pub fn resolver(&self) -> LocalResolver {
        LocalResolver {
            source: self.id.clone(),
            index: Arc::clone(&self.index),
            art_dir: self.art_dir.clone(),
        }
    }
}

/// Plays local tracks straight from the listener's file: no cache, no proxy, no copy.
///
/// The location is the file's path, which the player opens directly (the same as a
/// saved download). It runs before every network resolver.
#[derive(Clone)]
pub struct LocalResolver {
    source: SourceId,
    index: Arc<RwLock<Index>>,
    art_dir: PathBuf,
}

impl LocalResolver {
    /// The file was put in place of the one that was scanned. Unless it is the same song
    /// with its tags edited, it is another one: it gets its own entry, and `track` is gone.
    fn still_the_same(&self, track: &TrackId, path: &Path) -> Result<bool> {
        if fingerprint(path)? == track.local() {
            return Ok(true);
        }
        let read = read_track(&self.source, path, &self.art_dir);
        let mut index = self.index.write().map_err(|_| poisoned())?;
        let Some(old) = index.entries.get(track).filter(|e| e.path == path) else {
            return Ok(false); // Scanned again meanwhile.
        };
        if let Ok((new, _)) = &read
            && same_song(&old.track, new, path)
        {
            return Ok(true);
        }
        tracing::info!(%track, "the file is another song now");
        index.replace(track, path, read.ok());
        Ok(false)
    }
}

/// Whether `new` looks like `old` after its tags were edited: it lasts exactly as long, and
/// kept its title or its artists. A title that is only the file's name says nothing.
fn same_song(old: &Track, new: &Track, path: &Path) -> bool {
    let named = path.file_stem().and_then(|s| s.to_str()) != Some(new.title.as_str());
    old.duration_ms.is_some()
        && old.duration_ms == new.duration_ms
        && ((named && old.title == new.title)
            || (!new.artists.is_empty() && old.artists == new.artists))
}

#[async_trait]
impl StreamResolver for LocalResolver {
    fn id(&self) -> &str {
        "local"
    }

    fn priority(&self) -> i32 {
        -100
    }

    fn handles(&self, track: &TrackId) -> bool {
        track.source() == &self.source
    }

    async fn resolve(&self, track: &TrackId, _pref: &AudioPreference) -> Result<ResolvedStream> {
        let path = {
            let index = self.index.read().map_err(|_| poisoned())?;
            index.entries.get(track).map(|e| e.path.clone())
        }
        .ok_or_else(|| Error::not_found("local track"))?;
        let gone =
            || Error::not_found("local file (moved, replaced or deleted since the last scan)");
        // The file may have been moved or deleted since the last scan.
        let len = match tokio::fs::metadata(&path).await {
            Ok(m) if m.is_file() => m.len(),
            _ => return Err(gone()),
        };
        let (me, id, file) = (self.clone(), track.clone(), path.clone());
        let same = tokio::task::spawn_blocking(move || me.still_the_same(&id, &file))
            .await
            .map_err(|e| Error::internal(format!("checking the file failed: {e}")))??;
        if !same {
            return Err(gone());
        }
        let (codec, container) = format_of(&path);
        Ok(ResolvedStream {
            url: path.to_string_lossy().into_owned(),
            headers: Vec::new(),
            codec,
            container,
            bitrate_kbps: None,
            content_length: Some(len),
            expires_at_unix_ms: None,
            // Whole: the player opens the file itself; it never goes through the cache.
            fetch: FetchStrategy::Whole,
            loudness_db: None,
            resolved_by: "local".into(),
        })
    }
}

/// Codec and container guessed from the extension; the player probes the real format.
fn format_of(path: &Path) -> (AudioCodec, Container) {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    match ext.as_str() {
        "mp3" => (AudioCodec::Mp3, Container::Mp3),
        "flac" => (AudioCodec::Flac, Container::Flac),
        "m4a" | "aac" => (AudioCodec::Aac, Container::M4a),
        "ogg" => (AudioCodec::Vorbis, Container::Ogg),
        "opus" => (AudioCodec::Opus, Container::Ogg),
        _ => (AudioCodec::Other, Container::Other),
    }
}

fn poisoned() -> Error {
    Error::Internal {
        message: "local index lock poisoned".into(),
    }
}

fn is_hidden(name: &std::ffi::OsStr) -> bool {
    name.to_str().is_some_and(|n| n.starts_with('.'))
}

fn is_audio(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| AUDIO_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
}

/// Fingerprint of size + first and last 64 KiB, as 32 hex characters.
pub fn fingerprint(path: &Path) -> std::io::Result<String> {
    let mut f = File::open(path)?;
    let len = f.metadata()?.len();
    let mut h = Sha256::new();
    h.update(len.to_le_bytes());
    let mut buf = vec![0u8; EDGE_BYTES.min(len) as usize];
    f.read_exact(&mut buf)?;
    h.update(&buf);
    if len > EDGE_BYTES {
        let tail = EDGE_BYTES.min(len - EDGE_BYTES);
        f.seek(SeekFrom::Start(len - tail))?;
        let mut buf = vec![0u8; tail as usize];
        f.read_exact(&mut buf)?;
        h.update(&buf);
    }
    let d = h.finalize();
    Ok(d.iter().take(16).map(|b| format!("{b:02x}")).collect())
}

/// The largest cover kept. A bigger one is damage or a mistake.
const MAX_COVER_BYTES: usize = 32 * 1024 * 1024;

/// Keeps an embedded cover in `file`, unless it is there already. A write that was
/// interrupted earlier left a shorter file, which is replaced.
fn store_cover(file: &Path, data: &[u8]) -> Option<()> {
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    if data.is_empty() || data.len() > MAX_COVER_BYTES {
        return None;
    }
    if std::fs::metadata(file).is_ok_and(|m| m.is_file() && m.len() == data.len() as u64) {
        return Some(());
    }
    std::fs::create_dir_all(file.parent()?).ok()?;
    let part = file.with_extension(format!("{}.part", N.fetch_add(1, Ordering::Relaxed)));
    let done = std::fs::write(&part, data).and_then(|()| std::fs::rename(&part, file));
    if done.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    done.ok()
}

fn text(tag: Option<&Tag>, key: ItemKey) -> Option<String> {
    tag.and_then(|t| t.get_string(key))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// Splits "A; B", "A / B" and NUL-separated artist fields.
fn split_artists(raw: &str) -> Vec<String> {
    raw.split(['\0', ';', '/'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect()
}

fn read_track(
    source: &SourceId,
    path: &Path,
    art_dir: &Path,
) -> std::result::Result<(Track, Option<String>), String> {
    let local = fingerprint(path).map_err(|e| e.to_string())?;
    let id = TrackId::new(source.clone(), local.clone()).map_err(|e| e.to_string())?;
    let tagged = lofty::read_from_path(path).map_err(|e| e.to_string())?;
    let tag = tagged.primary_tag().or_else(|| tagged.first_tag());
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Unknown")
        .to_string();
    let title = tag
        .and_then(|t| t.title())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or(stem);
    let artists = tag
        .and_then(|t| t.artist())
        .map(|a| split_artists(&a))
        .unwrap_or_default()
        .into_iter()
        .map(|name| ArtistRef { id: None, name })
        .collect();
    let album = tag
        .and_then(|t| t.album())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(|title| AlbumRef { id: None, title });
    // Recording date first (ID3 TDRC/TYER, Vorbis DATE, MP4 ©day), then a bare year.
    let year = tag.and_then(|t| t.date()).map(|d| d.year).or_else(|| {
        text(tag, ItemKey::Year).and_then(|y| y.get(..4).and_then(|y| y.parse::<u16>().ok()))
    });
    let duration = tagged.properties().duration().as_millis() as u64;
    let artwork = tag
        .and_then(|t| t.pictures().first())
        .and_then(|pic| {
            let ext = match pic.mime_type().map(|m| m.as_str()) {
                Some("image/png") => "png",
                _ => "jpg",
            };
            let file = art_dir.join(format!("local-{local}.{ext}"));
            store_cover(&file, pic.data())?;
            Some(Artwork {
                url: format!("file://{}", file.display()),
                width: None,
                height: None,
            })
        })
        .into_iter()
        .collect();
    let track = Track {
        id,
        title,
        artists,
        album,
        duration_ms: (duration > 0).then_some(duration),
        track_number: tag.and_then(|t| t.track()),
        disc_number: tag.and_then(|t| t.disk()),
        year,
        isrc: text(tag, ItemKey::Isrc),
        artwork,
        bpm: text(tag, ItemKey::IntegerBpm)
            .or_else(|| text(tag, ItemKey::Bpm))
            .and_then(|b| b.parse::<f32>().ok()),
        loudness_db: None,
        explicit: false,
    };
    // ID3 keeps lyrics in USLT (UnsyncLyrics); Vorbis, APE and MP4 may use either key.
    let lyrics = text(tag, ItemKey::UnsyncLyrics).or_else(|| text(tag, ItemKey::Lyrics));
    Ok((track, lyrics))
}

/// Deletes the covers of songs that are gone or were edited (their ID changed). One
/// written after `started` may belong to a file that changed during the scan.
fn drop_old_covers(art_dir: &Path, index: &Index, started: std::time::SystemTime) {
    let wanted: std::collections::HashSet<PathBuf> = index
        .entries
        .values()
        .flat_map(|e| &e.track.artwork)
        .filter_map(|a| a.url.strip_prefix("file://").map(PathBuf::from))
        .collect();
    let Ok(files) = std::fs::read_dir(art_dir) else {
        return;
    };
    for f in files.filter_map(std::result::Result::ok) {
        let ours = f
            .file_name()
            .to_str()
            .is_some_and(|n| n.starts_with("local-"));
        let old = f
            .metadata()
            .and_then(|m| m.modified())
            .is_ok_and(|m| m < started);
        if ours && old && !wanted.contains(&f.path()) {
            let _ = std::fs::remove_file(f.path());
        }
    }
}

fn scan(
    source: &SourceId,
    roots: &[PathBuf],
    excluded: &[PathBuf],
    art_dir: &Path,
    progress: &Progress,
) -> (Index, ScanReport, HashMap<PathBuf, FolderStats>) {
    let started = std::time::SystemTime::now();
    let mut index = Index::default();
    let mut report = ScanReport::default();
    let mut stats: HashMap<PathBuf, FolderStats> = HashMap::new();
    // First find every audio file (fast), so progress has a total; then read tags.
    let mut found: Vec<(usize, PathBuf)> = Vec::new();
    for (r, root) in roots.iter().enumerate() {
        let st = stats.entry(root.clone()).or_default();
        if !root.is_dir() {
            report.missing_roots += 1;
            st.missing = true;
            continue;
        }
        let walk = walkdir::WalkDir::new(root)
            .follow_links(false)
            .sort_by_file_name()
            .into_iter()
            .filter_entry(|e| {
                e.depth() == 0
                    || (!is_hidden(e.file_name()) && !excluded.iter().any(|x| e.path() == x))
            });
        for entry in walk.filter_map(std::result::Result::ok) {
            if entry.file_type().is_file() && is_audio(entry.path()) {
                found.push((r, entry.into_path()));
                progress.total.store(found.len(), Ordering::SeqCst);
            }
        }
    }
    for (r, path) in &found {
        let path = path.as_path();
        let root = &roots[*r];
        {
            progress.done.fetch_add(1, Ordering::SeqCst);
            match read_track(source, path, art_dir) {
                Ok((track, lyrics)) => {
                    let id = track.id.clone();
                    if index.entries.contains_key(&id) {
                        continue; // the same file in two places: keep the first
                    }
                    index.order.push(id.clone());
                    stats.entry(root.clone()).or_default().tracks += 1;
                    index.entries.insert(id, Entry::new(path, track, lyrics));
                }
                Err(e) => {
                    report.unreadable += 1;
                    stats.entry(root.clone()).or_default().unreadable += 1;
                    tracing::debug!(error = %e, "unreadable local file");
                }
            }
        }
    }
    report.tracks = index.order.len();
    // A folder that isn't there now, or a file that can't be read, may be back later.
    if report.missing_roots == 0 && report.unreadable == 0 {
        drop_old_covers(art_dir, &index, started);
    }
    (index, report, stats)
}

#[async_trait]
impl MusicSource for LocalSource {
    fn id(&self) -> &SourceId {
        &self.id
    }

    fn display_name(&self) -> &str {
        "On this device"
    }

    fn capabilities(&self) -> SourceCapabilities {
        SourceCapabilities {
            search: true,
            lyrics: true,
            downloadable: false,
            requires_network: false,
            ..SourceCapabilities::default()
        }
    }

    fn availability(&self) -> Availability {
        let missing = self.missing.read().map(|m| *m).unwrap_or(0);
        let roots = self.roots.read().map(|r| r.len()).unwrap_or(0);
        if roots != 0 && missing == roots {
            Availability::Degraded {
                reason: "music folders not found".into(),
            }
        } else {
            Availability::Available
        }
    }

    async fn track(&self, id: &TrackId) -> Result<Track> {
        let index = self.index.read().map_err(|_| poisoned())?;
        index
            .entries
            .get(id)
            .map(|e| e.track.clone())
            .ok_or_else(|| Error::not_found(id.to_string()))
    }

    /// Every word of the query must appear in the title, artists, album or file name.
    async fn search(&self, query: &SearchQuery) -> Result<Page<SearchItem>> {
        if query.kind != SearchKind::Tracks {
            return Ok(Page::empty());
        }
        let words: Vec<String> = query
            .text
            .to_lowercase()
            .split_whitespace()
            .map(str::to_string)
            .collect();
        if words.is_empty() {
            return Ok(Page::empty());
        }
        let index = self.index.read().map_err(|_| poisoned())?;
        let items = index
            .order
            .iter()
            .filter_map(|id| index.entries.get(id))
            .filter(|e| words.iter().all(|w| e.haystack.contains(w.as_str())))
            .map(|e| SearchItem::Track(e.track.clone()))
            .collect();
        Ok(Page::last(items))
    }

    async fn lyrics(&self, id: &TrackId) -> Result<Option<Lyrics>> {
        let index = self.index.read().map_err(|_| poisoned())?;
        let entry = index
            .entries
            .get(id)
            .ok_or_else(|| Error::not_found(id.to_string()))?;
        Ok(entry.lyrics.clone().map(|body| Lyrics {
            body: LyricsBody::Plain(body),
            attribution: None,
            provider: self.id.clone(),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lofty::config::WriteOptions;
    use lofty::picture::{MimeType, Picture, PictureType};
    use lofty::tag::{TagExt, TagType};

    /// A valid one-second 8 kHz mono 16-bit WAV of a given tone.
    fn wav(path: &Path, tone: u16) {
        let samples: Vec<u8> = (0..8000u32)
            .flat_map(|i| (((i * u32::from(tone)) % 200) as i16 * 50).to_le_bytes())
            .collect();
        let mut out = Vec::new();
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&(36 + samples.len() as u32).to_le_bytes());
        out.extend_from_slice(b"WAVEfmt ");
        out.extend_from_slice(&16u32.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes()); // PCM
        out.extend_from_slice(&1u16.to_le_bytes()); // mono
        out.extend_from_slice(&8000u32.to_le_bytes());
        out.extend_from_slice(&16000u32.to_le_bytes());
        out.extend_from_slice(&2u16.to_le_bytes());
        out.extend_from_slice(&16u16.to_le_bytes());
        out.extend_from_slice(b"data");
        out.extend_from_slice(&(samples.len() as u32).to_le_bytes());
        out.extend_from_slice(&samples);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, out).unwrap();
    }

    fn tag(path: &Path, title: &str, artist: &str, album: &str, lyrics: Option<&str>) {
        let mut t = Tag::new(TagType::Id3v2);
        t.set_title(title.into());
        t.set_artist(artist.into());
        t.set_album(album.into());
        t.insert_text(ItemKey::RecordingDate, "1978".into());
        if let Some(l) = lyrics {
            t.insert_text(ItemKey::UnsyncLyrics, l.into());
        }
        t.push_picture(
            Picture::unchecked(vec![0x89, b'P', b'N', b'G', 1, 2, 3])
                .pic_type(PictureType::CoverFront)
                .mime_type(MimeType::Png)
                .build(),
        );
        t.save_to_path(path, WriteOptions::default()).unwrap();
    }

    #[test]
    fn a_cover_cut_short_is_written_again() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("art").join("local-a.png");
        store_cover(&file, b"the whole cover").unwrap();
        std::fs::write(&file, b"the wh").unwrap();
        store_cover(&file, b"the whole cover").unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"the whole cover");
        // Nothing half-written is left beside it.
        assert_eq!(
            std::fs::read_dir(dir.path().join("art")).unwrap().count(),
            1
        );

        let huge = vec![0; MAX_COVER_BYTES + 1];
        assert!(store_cover(&dir.path().join("b.png"), &huge).is_none());
        assert!(store_cover(&dir.path().join("c.png"), b"").is_none());
    }

    fn query(text: &str) -> SearchQuery {
        SearchQuery {
            text: text.into(),
            kind: SearchKind::Tracks,
            continuation: None,
        }
    }

    async fn titles(src: &LocalSource, q: &str) -> Vec<String> {
        src.search(&query(q))
            .await
            .unwrap()
            .items
            .into_iter()
            .map(|i| match i {
                SearchItem::Track(t) => t.title,
                _ => unreachable!(),
            })
            .collect()
    }

    struct Fixture {
        _dir: tempfile::TempDir,
        music: PathBuf,
        art: PathBuf,
    }

    fn fixture() -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let music = dir.path().join("Music");
        let a = music.join("Film songs/1978/mazha.wav");
        wav(&a, 3);
        tag(
            &a,
            "മഴ",
            "Ira Vell; Nila Rue",
            "Monsoon Tapes",
            Some("first line"),
        );
        let b = music.join("pachai.wav");
        wav(&b, 5);
        tag(&b, "பச்சை", "Aadhi Venn", "Green", None);
        let c = music.join("untagged song.wav");
        wav(&c, 7);
        wav(&music.join(".hidden/secret.wav"), 9);
        std::fs::write(music.join("notes.txt"), "not audio").unwrap();
        std::fs::write(music.join("broken.mp3"), b"not really an mp3").unwrap();
        let art = dir.path().join("art");
        Fixture {
            _dir: dir,
            music,
            art,
        }
    }

    #[tokio::test]
    async fn covers_of_removed_songs_go_unless_a_folder_is_missing() {
        let f = fixture();
        std::fs::remove_file(f.music.join("broken.mp3")).unwrap();
        let gone = f.music.join("Film songs");
        let src = LocalSource::new(vec![f.music.clone(), gone.clone()], f.art.clone()).unwrap();
        src.rescan().await.unwrap();
        let covers = || f.art.read_dir().unwrap().count();
        let all = covers();
        assert!(all > 1);
        std::fs::write(f.art.join("other.jpg"), b"not ours").unwrap();
        // File times can be coarse.
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;

        std::fs::remove_dir_all(&gone).unwrap();
        src.rescan().await.unwrap();
        assert_eq!(covers(), all + 1, "the folder may come back");

        let src = LocalSource::new(vec![f.music.clone()], f.art.clone()).unwrap();
        src.rescan().await.unwrap();
        assert_eq!(covers(), all, "one cover went, the other file stays");
    }

    #[tokio::test]
    async fn scans_reads_tags_and_skips_junk() {
        let f = fixture();
        let src = LocalSource::new(vec![f.music.clone()], f.art.clone()).unwrap();
        let report = src.rescan().await.unwrap();
        assert_eq!(
            report,
            ScanReport {
                tracks: 3,
                unreadable: 1,
                missing_roots: 0
            }
        );
        let mut all = titles(&src, "wav").await;
        all.sort();
        assert_eq!(all, vec!["untagged song", "பச்சை", "മഴ"]);

        let SearchItem::Track(t) = src.search(&query("മഴ")).await.unwrap().items.remove(0)
        else {
            unreachable!()
        };
        assert_eq!(t.artist_line(), "Ira Vell, Nila Rue");
        assert_eq!(t.album.as_ref().unwrap().title, "Monsoon Tapes");
        assert_eq!(t.year, Some(1978));
        assert_eq!(t.duration_ms, Some(1000));
        assert_eq!(t.id.source().as_str(), "local");
        assert!(t.artwork[0].url.starts_with("file://"));
        assert!(f.art.read_dir().unwrap().count() >= 1);
        let lyr = src.lyrics(&t.id).await.unwrap().unwrap();
        assert_eq!(lyr.body, LyricsBody::Plain("first line".into()));
        assert!(src.path_of(&t.id).unwrap().ends_with("mazha.wav"));
        assert_eq!(src.track(&t.id).await.unwrap().title, "മഴ");
    }

    #[tokio::test]
    async fn search_matches_every_word_case_insensitively() {
        let f = fixture();
        let src = LocalSource::new(vec![f.music.clone()], f.art.clone()).unwrap();
        src.rescan().await.unwrap();
        assert_eq!(titles(&src, "ira MONSOON").await, vec!["മഴ"]);
        assert_eq!(titles(&src, "aadhi").await, vec!["பச்சை"]);
        assert_eq!(titles(&src, "untagged").await, vec!["untagged song"]);
        assert!(titles(&src, "ira aadhi").await.is_empty());
        assert!(titles(&src, "   ").await.is_empty());
        let albums = src
            .search(&SearchQuery {
                kind: SearchKind::Albums,
                ..query("green")
            })
            .await
            .unwrap();
        assert!(albums.items.is_empty());
    }

    #[tokio::test]
    async fn ids_survive_moving_and_renaming() {
        let f = fixture();
        let src = LocalSource::new(vec![f.music.clone()], f.art.clone()).unwrap();
        src.rescan().await.unwrap();
        let id = |src: &LocalSource| {
            let idx = src.index.read().unwrap();
            idx.entries
                .values()
                .find(|e| e.track.title == "பச்சை")
                .unwrap()
                .track
                .id
                .clone()
        };
        let before = id(&src);
        std::fs::create_dir_all(f.music.join("moved")).unwrap();
        std::fs::rename(
            f.music.join("pachai.wav"),
            f.music.join("moved/renamed.wav"),
        )
        .unwrap();
        src.rescan().await.unwrap();
        assert_eq!(id(&src), before);
        assert!(src.path_of(&before).unwrap().ends_with("moved/renamed.wav"));
    }

    #[tokio::test]
    async fn never_modifies_files() {
        let f = fixture();
        let path = f.music.join("pachai.wav");
        let before = std::fs::read(&path).unwrap();
        let src = LocalSource::new(vec![f.music.clone()], f.art.clone()).unwrap();
        src.rescan().await.unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), before);
    }

    #[tokio::test]
    async fn duplicate_files_appear_once() {
        let f = fixture();
        std::fs::copy(f.music.join("pachai.wav"), f.music.join("copy.wav")).unwrap();
        let src = LocalSource::new(vec![f.music.clone()], f.art.clone()).unwrap();
        assert_eq!(src.rescan().await.unwrap().tracks, 3);
    }

    #[tokio::test]
    async fn missing_folders_degrade_instead_of_failing() {
        let dir = tempfile::tempdir().unwrap();
        let src = LocalSource::new(vec![dir.path().join("nope")], dir.path().join("art")).unwrap();
        let r = src.rescan().await.unwrap();
        assert_eq!(r.missing_roots, 1);
        assert!(matches!(src.availability(), Availability::Degraded { .. }));
        assert!(titles(&src, "x").await.is_empty());
        let unknown = TrackId::new(SourceId::new("local").unwrap(), "abc").unwrap();
        assert!(matches!(
            src.track(&unknown).await,
            Err(Error::NotFound { .. })
        ));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn symlink_loops_are_not_followed() {
        let f = fixture();
        std::os::unix::fs::symlink(&f.music, f.music.join("loop")).unwrap();
        let src = LocalSource::new(vec![f.music.clone()], f.art.clone()).unwrap();
        assert_eq!(src.rescan().await.unwrap().tracks, 3);
    }

    #[test]
    fn fingerprint_depends_on_content_not_name() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b, c) = (
            dir.path().join("a.wav"),
            dir.path().join("b.wav"),
            dir.path().join("c.wav"),
        );
        wav(&a, 3);
        wav(&c, 4);
        std::fs::copy(&a, &b).unwrap();
        assert_eq!(fingerprint(&a).unwrap(), fingerprint(&b).unwrap());
        assert_ne!(fingerprint(&a).unwrap(), fingerprint(&c).unwrap());
        assert_eq!(fingerprint(&a).unwrap().len(), 32);
    }

    #[tokio::test]
    async fn resolver_plays_the_file_and_sees_rescans() {
        let f = fixture();
        let src = LocalSource::new(vec![f.music.clone()], f.art.clone()).unwrap();
        let res = src.resolver();
        // Before the first scan nothing is known.
        let unknown = TrackId::new(SourceId::new("local").unwrap(), "abc").unwrap();
        assert!(matches!(
            res.resolve(&unknown, &AudioPreference::default()).await,
            Err(Error::NotFound { .. })
        ));

        src.rescan().await.unwrap();
        let SearchItem::Track(t) = src.search(&query("മഴ")).await.unwrap().items.remove(0)
        else {
            unreachable!()
        };
        assert!(res.handles(&t.id));
        let other = TrackId::new(SourceId::new("ytmusic").unwrap(), "Jb6gcoR266U").unwrap();
        assert!(!res.handles(&other));

        let s = res
            .resolve(&t.id, &AudioPreference::default())
            .await
            .unwrap();
        assert!(s.url.ends_with("mazha.wav"));
        assert_eq!(s.fetch, FetchStrategy::Whole);
        assert_eq!(
            s.content_length,
            Some(std::fs::metadata(&s.url).unwrap().len())
        );
        assert_eq!(s.resolved_by, "local");

        // Deleted after the scan: a clear not-found, not a broken player.
        std::fs::remove_file(&s.url).unwrap();
        assert!(matches!(
            res.resolve(&t.id, &AudioPreference::default()).await,
            Err(Error::NotFound { .. })
        ));
    }

    #[tokio::test]
    async fn a_replaced_file_is_another_song() {
        let f = fixture();
        let src = LocalSource::new(vec![f.music.clone()], f.art.clone()).unwrap();
        src.rescan().await.unwrap();
        let find = |title: &str| src.tracks().into_iter().find(|t| t.title == title);
        let res = src.resolver();
        let pref = AudioPreference::default();
        let old = find("മഴ").unwrap();
        let path = src.path_of(&old.id).unwrap();

        // Edited tags change the file, but not the song.
        let mut tagged = lofty::read_from_path(&path).unwrap();
        tagged
            .primary_tag_mut()
            .unwrap()
            .set_album("Another album, with a longer name".into());
        tagged
            .save_to_path(&path, lofty::config::WriteOptions::default())
            .unwrap();
        assert_ne!(fingerprint(&path).unwrap(), old.id.local());
        assert!(res.resolve(&old.id, &pref).await.is_ok());

        // Another recording at the same place doesn't play as the old one, and is found
        // under its own name.
        wav(&path, 888);
        assert!(matches!(
            res.resolve(&old.id, &pref).await,
            Err(Error::NotFound { .. })
        ));
        assert!(find("മഴ").is_none());
        let new = find("mazha").unwrap();
        assert_eq!(src.track_count(), 3);
        assert!(res.resolve(&new.id, &pref).await.is_ok());
        assert!(titles(&src, "ira").await.is_empty());

        // The same for a file without tags, and for one that isn't music any more.
        wav(&path, 999);
        assert!(res.resolve(&new.id, &pref).await.is_err());
        let newer = find("mazha").unwrap();
        std::fs::write(&path, b"no music").unwrap();
        assert!(res.resolve(&newer.id, &pref).await.is_err());
        assert_eq!(src.track_count(), 2);
    }

    #[tokio::test]
    async fn excluded_folders_are_skipped() {
        let f = fixture();
        let src = LocalSource::new(vec![f.music.clone()], f.art.clone())
            .unwrap()
            .excluding(vec![f.music.join("Film songs")]);
        src.rescan().await.unwrap();
        let mut all = titles(&src, "wav").await;
        all.sort();
        assert!(!all.contains(&"മഴ".to_string()));
        assert!(all.contains(&"untagged song".to_string()));
    }

    #[tokio::test]
    async fn folders_can_change_and_report_per_folder_results() {
        let f = fixture();
        let film = f.music.join("Film songs");
        let gone = f.music.join("not here");
        let src = LocalSource::new(vec![film.clone()], f.art.clone()).unwrap();
        assert!(src.scan_progress().is_none());
        assert_eq!(src.rescan().await.unwrap().tracks, 1);
        assert_eq!(
            src.folder_stats()[&film],
            FolderStats {
                tracks: 1,
                unreadable: 0,
                missing: false
            }
        );

        src.set_roots(vec![f.music.clone(), gone.clone()]);
        assert_eq!(src.roots(), vec![f.music.clone(), gone.clone()]);
        let r = src.rescan().await.unwrap();
        assert_eq!((r.tracks, r.unreadable, r.missing_roots), (3, 1, 1));
        let stats = src.folder_stats();
        assert_eq!(stats[&f.music].tracks, 3);
        assert_eq!(stats[&f.music].unreadable, 1);
        assert!(stats[&gone].missing);
        assert!(!stats.contains_key(&film), "old folder dropped");
        assert!(src.scan_progress().is_none(), "not scanning after it ends");

        src.set_roots(vec![]);
        src.rescan().await.unwrap();
        assert_eq!(src.track_count(), 0);
    }

    #[test]
    fn formats_from_extension() {
        assert_eq!(
            format_of(Path::new("a.MP3")),
            (AudioCodec::Mp3, Container::Mp3)
        );
        assert_eq!(
            format_of(Path::new("a.opus")),
            (AudioCodec::Opus, Container::Ogg)
        );
        assert_eq!(
            format_of(Path::new("a.m4a")),
            (AudioCodec::Aac, Container::M4a)
        );
        assert_eq!(
            format_of(Path::new("a.wav")),
            (AudioCodec::Other, Container::Other)
        );
    }
}
