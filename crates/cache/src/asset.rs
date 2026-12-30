use std::io::SeekFrom;
use std::path::PathBuf;
use std::sync::Arc;

use bytes::Bytes;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};
use tokio::sync::Mutex;

use crate::fetch::{AssetIdentity, ChunkFetcher, FetchError, Source};
use crate::open_files::Reservation;

#[derive(Debug, thiserror::Error)]
pub enum CacheError {
    #[error("transfer paused by save policy")]
    SavePaused,
    #[error(transparent)]
    Fetch(#[from] FetchError),
    /// The refreshed source is a different file; the partial copy was discarded.
    #[error("source changed; partial download restarted")]
    IdentityChanged,
    /// Still refused after one refresh.
    #[error("source keeps refusing access")]
    Denied,
    #[error("read past end of asset")]
    OutOfRange,
    #[error("verification failed: {0}")]
    Verify(String),
    #[error("i/o: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Clone)]
pub struct AssetConfig {
    /// Directory holding the partial file, its progress file and the published file.
    pub dir: PathBuf,
    /// Filesystem-safe asset ID (letters, digits, `-`, `_`).
    pub id: String,
    /// File extension of the published file, e.g. `webm` or `m4a`.
    pub extension: String,
    /// Chunk size; 1 MiB is the YouTube default.
    pub chunk_bytes: u64,
    /// Size of the small first piece fetched alongside chunk 0 when playback starts,
    /// so the player gets its first bytes without waiting for the whole chunk. 0 turns
    /// it off; it is also off when not smaller than `chunk_bytes`. See [`HEAD_BYTES`].
    pub head_bytes: u64,
    /// MIME type the proxy reports.
    pub mime: String,
}

/// Default [`AssetConfig::head_bytes`]: 256 KiB. On a phone over mobile data a 1 MiB
/// YouTube chunk took about 2.5 s; a quarter of it arrives in well under a second.
pub const HEAD_BYTES: u64 = 256 * 1024;

/// Ready chunks out of total, for "38 of 40 ready" style status.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Progress {
    pub done: usize,
    pub total: usize,
    pub published: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Meta {
    pub(crate) identity: AssetIdentity,
    chunk_bytes: u64,
    pub(crate) done: Vec<bool>,
    /// SHA-256 of each chunk as it was written. Progress from before this was kept has
    /// none, and those chunks are fetched again.
    #[serde(default)]
    chunk_sha256: Vec<Option<String>>,
    first_chunk_sha256: Option<String>,
    sha256: Option<String>,
    published: bool,
}

/// The most chunks a file may have. Far more than any song needs (64 GiB at 1 MiB each);
/// a source that claims more is wrong, and the lists kept per chunk would fill the memory.
const MAX_CHUNKS: u64 = 65_536;

/// The largest chunk. One is held in memory while it is fetched.
const MAX_CHUNK_BYTES: u64 = 64 * 1024 * 1024;

fn chunk_count(content_length: u64, chunk_bytes: u64) -> Result<usize, CacheError> {
    if chunk_bytes == 0 || chunk_bytes > MAX_CHUNK_BYTES {
        return Err(CacheError::Verify(format!("chunk size {chunk_bytes}")));
    }
    let n = content_length.div_ceil(chunk_bytes);
    if n > MAX_CHUNKS {
        return Err(CacheError::Verify(format!(
            "{content_length} bytes in chunks of {chunk_bytes} is too many"
        )));
    }
    Ok(n as usize)
}

impl Meta {
    /// Needs a length and chunk size that [`chunk_count`] accepts.
    fn fresh(identity: AssetIdentity, chunk_bytes: u64) -> Self {
        let n = identity.content_length.div_ceil(chunk_bytes) as usize;
        Self {
            identity,
            chunk_bytes,
            done: vec![false; n],
            chunk_sha256: vec![None; n],
            first_chunk_sha256: None,
            sha256: None,
            published: false,
        }
    }

    /// Whether all of the audio at `path` is still what was written. Reads all of it. The
    /// checksum of the whole file counts only while no chunk's own one speaks against it.
    pub(crate) fn vouches_for(&self, path: &std::path::Path) -> std::io::Result<bool> {
        use std::io::Read;
        let mut file = std::fs::File::open(path)?;
        let mut all = Sha256::new();
        let mut pieces = Vec::with_capacity(self.done.len());
        let mut piece = Vec::new();
        while {
            piece.clear();
            file.by_ref()
                .take(self.chunk_bytes)
                .read_to_end(&mut piece)?
                > 0
        } {
            all.update(&piece);
            pieces.push(Some(hex(&Sha256::digest(&piece))));
        }
        let mut known = self.chunk_sha256.iter().zip(&pieces);
        if pieces.len() != self.done.len() || known.any(|(k, p)| k.is_some() && k != p) {
            return Ok(false);
        }
        Ok(self.chunk_sha256 == pieces || self.sha256 == Some(hex(&all.finalize())))
    }
}

struct State {
    meta: Meta,
    /// Chunks known to be intact on disk: written, or checked, since this was opened. The
    /// app or the phone may have stopped in the middle of an earlier write.
    intact: std::collections::HashSet<usize>,
    fetcher: Arc<dyn ChunkFetcher>,
    /// Bumped whenever the partial file starts over (a new or changed source).
    /// A chunk fetched under an older epoch belongs to the old file and is dropped,
    /// so two files are never spliced together.
    epoch: u64,
}

impl State {
    /// Starts the partial file over for `identity`, dropping chunks still in flight.
    fn restart(&mut self, identity: AssetIdentity) {
        self.meta = Meta::fresh(identity, self.meta.chunk_bytes);
        self.intact.clear();
        self.epoch += 1;
    }
}

/// One audio file being streamed, cached and possibly saved.
pub struct Asset {
    cfg: AssetConfig,
    source: Arc<dyn Source>,
    state: Mutex<State>,
    /// One lock per chunk, grown when the source changes to a longer file.
    chunk_locks: std::sync::Mutex<Vec<Arc<Mutex<()>>>>,
    /// The first `head_bytes`, fetched once while chunk 0 is still on its way. The lock
    /// is held during the fetch, so concurrent starts share one request.
    head: Mutex<Option<Bytes>>,
    /// Bumped when chunk 0 turns out not to match the head, so a stream that already
    /// sent the head can tell and stop instead of splicing two files together.
    head_epoch: std::sync::atomic::AtomicU64,
    /// Keeps the files from being pruned while this is open.
    _files: Reservation,
    /// The chunk read last, checked against its checksum. A player reads a chunk in small
    /// pieces; with this each one is read and checked once, not once per piece.
    last: std::sync::Mutex<Option<CheckedChunk>>,
}

struct CheckedChunk {
    epoch: u64,
    index: usize,
    bytes: Bytes,
}

/// What is on disk isn't what was written: this chunk, or the file as a whole.
struct Broken {
    published: bool,
    chunk: Option<usize>,
}

/// How often a file that turns out damaged is repaired before giving up.
const REPAIRS: usize = 2;

impl Asset {
    /// Opens (or resumes) an asset. Saved progress is reused only if the source still
    /// has the same identity; otherwise the partial file restarts.
    pub async fn open(cfg: AssetConfig, source: Arc<dyn Source>) -> Result<Arc<Self>, CacheError> {
        chunk_count(0, cfg.chunk_bytes)?;
        let files = Reservation::new(&cfg.dir, &cfg.id);
        tokio::fs::create_dir_all(&cfg.dir).await?;
        let (identity, fetcher) = source.open().await?;
        let count = chunk_count(identity.content_length, cfg.chunk_bytes)?;
        let known = match tokio::fs::read(meta_path(&cfg)).await {
            Ok(raw) => serde_json::from_slice::<Meta>(&raw).ok(),
            Err(_) => None,
        };
        let another = known.as_ref().is_some_and(|m| m.identity != identity);
        let mut meta = known
            .filter(|m| {
                m.identity == identity && m.chunk_bytes == cfg.chunk_bytes && m.done.len() == count
            })
            .unwrap_or_else(|| Meta::fresh(identity.clone(), cfg.chunk_bytes));
        meta.chunk_sha256.resize(meta.done.len(), None);

        let fin = final_path(&cfg);
        let final_len = file_len(&fin).await;
        // A published file is trusted only if its checksum still matches the one
        // recorded when it was published (in the progress file, or the sidecar that
        // survives losing it). A damaged file, or one from another source, is discarded and
        // fetched again. One whose checksum can't be read isn't used either, but it stays
        // until the new copy takes its place: the checksum may be readable next time.
        let mut unknown = false;
        let verified = if final_len == Some(identity.content_length) && !another {
            let expected = match meta.sha256.clone() {
                Some(d) => Some(d),
                None => match tokio::fs::read_to_string(digest_path(&cfg)).await {
                    Ok(s) => recorded_digest(&s, &identity),
                    Err(_) => {
                        unknown = true;
                        None
                    }
                },
            };
            match expected {
                Some(want) => {
                    let (got, chunks) = file_digest(&fin, cfg.chunk_bytes).await?;
                    let mut known = meta.chunk_sha256.iter().zip(&chunks);
                    let same = known.all(|(k, c)| k.as_ref().is_none_or(|k| k == c));
                    if got == want && same && chunks.len() == count {
                        meta.sha256 = Some(want);
                        // Files from before these were kept get them here.
                        meta.chunk_sha256 = chunks.into_iter().map(Some).collect();
                        true
                    } else {
                        tracing::warn!(asset = %cfg.id, report = "recovered", code = "cache_damaged", "a kept song was damaged; fetching it again");
                        false
                    }
                }
                None => false,
            }
        } else {
            false
        };
        if verified {
            meta.published = true;
            meta.done.iter_mut().for_each(|d| *d = true);
        } else {
            if final_len.is_some() && !unknown {
                let _ = tokio::fs::remove_file(&fin).await;
                let _ = tokio::fs::remove_file(digest_path(&cfg)).await;
            }
            if meta.published {
                meta = Meta::fresh(identity.clone(), cfg.chunk_bytes);
            }
        }
        if !meta.published {
            let part = tokio::fs::OpenOptions::new()
                .create(true)
                .write(true)
                .truncate(false)
                .open(part_path(&cfg))
                .await?;
            if part.metadata().await?.len() != identity.content_length {
                part.set_len(identity.content_length).await?;
                if meta.done.iter().any(|d| *d) {
                    meta = Meta::fresh(identity.clone(), cfg.chunk_bytes);
                }
            }
        }
        write_meta(&cfg, &meta).await?;
        let chunk_locks = std::sync::Mutex::new(
            (0..meta.done.len())
                .map(|_| Arc::new(Mutex::new(())))
                .collect(),
        );
        Ok(Arc::new(Self {
            cfg,
            source,
            state: Mutex::new(State {
                meta,
                intact: Default::default(),
                fetcher,
                epoch: 0,
            }),
            chunk_locks,
            head: Mutex::new(None),
            head_epoch: std::sync::atomic::AtomicU64::new(0),
            _files: files,
            last: std::sync::Mutex::new(None),
        }))
    }

    pub fn config(&self) -> &AssetConfig {
        &self.cfg
    }

    pub async fn len(&self) -> u64 {
        self.state.lock().await.meta.identity.content_length
    }

    pub async fn is_empty(&self) -> bool {
        self.len().await == 0
    }

    pub async fn progress(&self) -> Progress {
        let s = self.state.lock().await;
        Progress {
            done: s.meta.done.iter().filter(|d| **d).count(),
            total: s.meta.done.len(),
            published: s.meta.published,
        }
    }

    /// Reads `len` bytes at `offset`, fetching missing chunks first. Damaged ones are
    /// noticed and fetched again.
    pub async fn read(&self, offset: u64, len: u64) -> Result<Bytes, CacheError> {
        for _ in 0..=REPAIRS {
            match self.read_once(offset, len).await? {
                Ok(b) => return Ok(b),
                Err(Broken {
                    published,
                    chunk: Some(i),
                }) => {
                    let mut s = self.state.lock().await;
                    if s.meta.published == published && i < s.meta.done.len() {
                        self.reopen(&mut s, &[i]).await?;
                    }
                }
                Err(b) => self.recheck(b.published).await?,
            }
        }
        Err(CacheError::Verify("the file keeps changing on disk".into()))
    }

    /// The whole file's checksum, once it is published.
    pub async fn sha256(&self) -> Option<String> {
        let s = self.state.lock().await;
        s.meta.sha256.clone().filter(|_| s.meta.published)
    }

    /// These chunks are damaged: the next read or save fetches them again. A published file
    /// goes back to being a part file, so the rest of it is kept.
    async fn reopen(&self, s: &mut State, damaged: &[usize]) -> Result<(), CacheError> {
        if s.meta.published {
            // Whoever waits for this can stop at any `await`, so there is none until the
            // disk and `s` agree again. If it fails, nothing has changed.
            match std::fs::rename(final_path(&self.cfg), part_path(&self.cfg)) {
                // It is gone: `ensure_chunk` makes a new one.
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    s.meta.done.iter_mut().for_each(|d| *d = false);
                }
                done => done?,
            }
            s.intact.clear();
            s.meta.published = false;
            s.meta.sha256 = None;
        }
        for &i in damaged {
            tracing::warn!(asset = %self.cfg.id, chunk = i, report = "recovered", code = "cache_damaged", "damaged on disk; fetching it again");
            s.meta.done[i] = false;
            s.intact.remove(&i);
        }
        self.forget_last();
        // Only the next start needs this, and it checks what is on disk anyway.
        if let Err(e) = write_meta(&self.cfg, &s.meta).await {
            tracing::warn!(asset = %self.cfg.id, error = %e, "couldn't note the damage");
        }
        Ok(())
    }

    fn last(&self) -> std::sync::MutexGuard<'_, Option<CheckedChunk>> {
        self.last
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn forget_last(&self) {
        *self.last() = None;
    }

    /// The file wasn't what it should be when it was seen as `published`. Whatever is
    /// missing from it is fetched again by the next read.
    async fn recheck(&self, published: bool) -> Result<(), CacheError> {
        let mut s = self.state.lock().await;
        if s.meta.published != published {
            return Ok(()); // It moved to its final name meanwhile.
        }
        let len = s.meta.identity.content_length;
        if published {
            if file_len(&final_path(&self.cfg)).await == Some(len) {
                return Ok(());
            }
            tracing::warn!(asset = %self.cfg.id, "the cached file is gone; fetching it again");
            s.meta = Meta::fresh(s.meta.identity.clone(), s.meta.chunk_bytes);
        }
        self.forget_last();
        s.intact.clear();
        let part = tokio::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(false)
            .open(part_path(&self.cfg))
            .await?;
        if part.metadata().await?.len() != len {
            part.set_len(len).await?;
        }
        write_meta(&self.cfg, &s.meta).await
    }

    async fn read_once(&self, offset: u64, len: u64) -> Result<Result<Bytes, Broken>, CacheError> {
        let (total, chunk, epoch) = {
            let s = self.state.lock().await;
            (s.meta.identity.content_length, s.meta.chunk_bytes, s.epoch)
        };
        if len == 0 {
            return Ok(Ok(Bytes::new()));
        }
        let end = offset.checked_add(len).ok_or(CacheError::OutOfRange)?;
        if end > total {
            return Err(CacheError::OutOfRange);
        }
        let (first, last) = (offset / chunk, (end - 1) / chunk);
        for i in first..=last {
            self.ensure_chunk(i as usize, &|| true).await?;
        }
        let mut all = bytes::BytesMut::new();
        for i in first..=last {
            let bytes = match self.checked_chunk(i as usize, epoch).await? {
                Ok(b) => b,
                Err(broken) => return Ok(Err(broken)),
            };
            let start = i * chunk;
            let from = offset.max(start) - start;
            let to = end.min(start + chunk) - start;
            let piece = bytes.slice(from as usize..to as usize);
            if first == last {
                return Ok(Ok(piece));
            }
            all.extend_from_slice(&piece);
        }
        Ok(Ok(all.freeze()))
    }

    /// Chunk `i` as it was written, whatever happened to the file since. Not all storage is
    /// good, and others may be able to reach it.
    async fn checked_chunk(
        &self,
        i: usize,
        epoch: u64,
    ) -> Result<Result<Bytes, Broken>, CacheError> {
        let known = |l: &&CheckedChunk| l.epoch == epoch && l.index == i;
        if let Some(l) = self.last().as_ref().filter(known) {
            return Ok(Ok(l.bytes.clone()));
        }
        let (published, path, start, len, want) = {
            let s = self.state.lock().await;
            if s.epoch != epoch {
                // The file changed while these chunks were filled, so the range could
                // mix the two files.
                return Err(CacheError::IdentityChanged);
            }
            let start = i as u64 * s.meta.chunk_bytes;
            let end = (start + s.meta.chunk_bytes).min(s.meta.identity.content_length);
            let path = if s.meta.published {
                final_path(&self.cfg)
            } else {
                part_path(&self.cfg)
            };
            let want = s.meta.chunk_sha256.get(i).cloned().flatten();
            (s.meta.published, path, start, end - start, want)
        };
        let read = async {
            let mut f = tokio::fs::File::open(path).await?;
            f.seek(SeekFrom::Start(start)).await?;
            let mut buf = vec![0u8; len as usize];
            f.read_exact(&mut buf).await?;
            std::io::Result::Ok(Bytes::from(buf))
        };
        let bytes = match read.await {
            Ok(b) => b,
            // Published just now, cut short or gone.
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::NotFound | std::io::ErrorKind::UnexpectedEof
                ) =>
            {
                return Ok(Err(Broken {
                    published,
                    chunk: None,
                }));
            }
            Err(e) => return Err(e.into()),
        };
        if want != Some(hex(&Sha256::digest(&bytes))) {
            return Ok(Err(Broken {
                published,
                chunk: Some(i),
            }));
        }
        *self.last() = Some(CheckedChunk {
            epoch,
            index: i,
            bytes: bytes.clone(),
        });
        Ok(Ok(bytes))
    }

    /// The size of the early first piece, or 0 when there is none for this asset.
    pub async fn head_len(&self) -> u64 {
        let (total, chunk) = {
            let s = self.state.lock().await;
            (s.meta.identity.content_length, s.meta.chunk_bytes)
        };
        let head = self.cfg.head_bytes;
        if head == 0 || head >= chunk || head >= total {
            0
        } else {
            head
        }
    }

    /// Changes whenever early bytes already handed out turned out to be wrong. A stream
    /// that served [`Asset::read_head`] bytes must stop if this differs from the value
    /// it read before them.
    pub fn head_epoch(&self) -> u64 {
        self.head_epoch.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// Like [`Asset::read`] for a range inside the first [`Asset::head_len`] bytes, but
    /// when chunk 0 isn't cached yet it answers from a small separate request instead
    /// of waiting for the whole chunk. Chunk 0 is fetched in the background at the same
    /// time, and checked against the early bytes when it lands.
    pub async fn read_head(self: &Arc<Self>, offset: u64, len: u64) -> Result<Bytes, CacheError> {
        let head = self.head_len().await;
        let end = offset.checked_add(len).ok_or(CacheError::OutOfRange)?;
        let chunk0_done = self
            .state
            .lock()
            .await
            .meta
            .done
            .first()
            .copied()
            .unwrap_or(true);
        if head == 0 || end > head || chunk0_done {
            return self.read(offset, len).await;
        }
        if len == 0 {
            return Ok(Bytes::new());
        }
        let this = Arc::clone(self);
        tokio::spawn(async move {
            if let Err(e) = this.ensure_chunk(0, &|| true).await {
                tracing::debug!(error = %e, "background chunk 0 failed; the next read retries");
            }
        });
        let mut early = self.head.lock().await;
        if early.is_none() {
            let fetcher = self.state.lock().await.fetcher.clone();
            match fetcher.fetch(0, head - 1).await {
                Ok(b) if b.len() as u64 == head => *early = Some(b),
                // Expired, failed or short: chunk 0's own path refreshes and retries.
                _ => {
                    drop(early);
                    return self.read(offset, len).await;
                }
            }
        }
        match early.as_ref() {
            Some(b) => Ok(b.slice(offset as usize..end as usize)),
            None => Err(CacheError::OutOfRange),
        }
    }

    /// Fills every missing chunk, checks each one on disk and publishes the file
    /// atomically. Returns the published path.
    pub async fn save(&self) -> Result<PathBuf, CacheError> {
        self.save_while(|| true).await
    }

    /// Check the caller's transfer policy before each network request, including
    /// retries. A shared playback request remains independent of this save.
    pub async fn save_while(
        &self,
        allowed: impl Fn() -> bool + Sync,
    ) -> Result<PathBuf, CacheError> {
        for _ in 0..=REPAIRS {
            if let Some(path) = self.try_save(&allowed).await? {
                return Ok(path);
            }
        }
        Err(CacheError::Verify("the file keeps changing on disk".into()))
    }

    /// `None` if something on disk wasn't right. The next try fetches that again.
    async fn try_save(
        &self,
        allowed: &(dyn Fn() -> bool + Sync),
    ) -> Result<Option<PathBuf>, CacheError> {
        let n = self.state.lock().await.meta.done.len();
        for i in 0..n {
            self.ensure_chunk(i, allowed).await?;
        }
        let fin = final_path(&self.cfg);
        let (published, chunk_bytes, len, epoch) = {
            let s = self.state.lock().await;
            (
                s.meta.published,
                s.meta.chunk_bytes,
                s.meta.identity.content_length,
                s.epoch,
            )
        };
        let part = part_path(&self.cfg);
        let on_disk = file_len(if published { &fin } else { &part }).await;
        if on_disk != Some(len) {
            self.recheck(published).await?;
            return Ok(None);
        }
        // Every chunk is on disk, so nothing writes the file any more: hash it in bounded
        // reads without holding the state lock, so playback keeps reading. A file that was
        // published before is checked too: it may have been damaged since.
        let file = if published { &fin } else { &part };
        let (sha, chunks) = file_digest(file, chunk_bytes).await?;

        let mut s = self.state.lock().await;
        if s.meta.published != published {
            return Ok(None); // Published, or found damaged, meanwhile: look again.
        }
        if s.epoch != epoch {
            return Err(CacheError::IdentityChanged);
        }
        if s.meta.done.iter().any(|d| !d) {
            return Ok(None); // A read found damage meanwhile.
        }
        // What is on disk must be what was fetched: the storage may have been full, or the
        // file changed. The checksum of the whole file would only confirm the damage.
        let wanted = s.meta.chunk_sha256.iter().enumerate();
        let damaged: Vec<usize> = wanted
            .filter(|(i, want)| want.is_none() || want.as_ref() != chunks.get(*i))
            .map(|(i, _)| i)
            .collect();
        if !damaged.is_empty() {
            self.reopen(&mut s, &damaged).await?;
            return Ok(None);
        }
        if published {
            return Ok(Some(fin));
        }
        // Record the checksum before the file appears under its final name, so a crash
        // at any point leaves either an unpublished part file or a verifiable one.
        let record = format!("{sha}\n{}\n", s.meta.identity.source_key);
        tokio::fs::write(digest_path(&self.cfg), record).await?;
        s.meta.sha256 = Some(sha);
        write_meta(&self.cfg, &s.meta).await?;
        // No `await` in between, as in `reopen`.
        std::fs::rename(&part, &fin)?;
        s.meta.published = true;
        write_meta(&self.cfg, &s.meta).await?;
        Ok(Some(fin))
    }

    /// Forgets every byte kept, so the next read fetches them again. For a file the player
    /// can't make sense of although nothing was wrong with fetching or keeping it.
    pub async fn start_over(&self) -> Result<(), CacheError> {
        let mut s = self.state.lock().await;
        let identity = s.meta.identity.clone();
        s.restart(identity);
        self.forget_last();
        // First, so that a stop halfway leaves no finished file to trust.
        let _ = tokio::fs::remove_file(final_path(&self.cfg)).await;
        let _ = tokio::fs::remove_file(digest_path(&self.cfg)).await;
        write_meta(&self.cfg, &s.meta).await?;
        let part = tokio::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(part_path(&self.cfg))
            .await?;
        part.set_len(s.meta.identity.content_length).await?;
        drop(s);
        *self.head.lock().await = None;
        self.head_epoch
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok(())
    }

    async fn ensure_chunk(
        &self,
        i: usize,
        allowed: &(dyn Fn() -> bool + Sync),
    ) -> Result<(), CacheError> {
        let lock = {
            let n = self.state.lock().await.meta.done.len();
            if i >= n {
                return Err(CacheError::OutOfRange);
            }
            let mut locks = self
                .chunk_locks
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            while locks.len() < n {
                locks.push(Arc::new(Mutex::new(())));
            }
            locks[i].clone()
        };
        let _guard = lock.lock().await;
        let (start, end, fetcher, epoch) = {
            let mut s = self.state.lock().await;
            let Some(done) = s.meta.done.get(i).copied() else {
                return Err(CacheError::OutOfRange);
            };
            if done && (s.meta.published || s.intact.contains(&i)) {
                return Ok(());
            }
            let start = i as u64 * s.meta.chunk_bytes;
            let end = (start + s.meta.chunk_bytes).min(s.meta.identity.content_length) - 1;
            if done && self.is_intact(&s.meta, i, start, end).await {
                s.intact.insert(i);
                return Ok(());
            }
            (start, end, s.fetcher.clone(), s.epoch)
        };
        if !allowed() {
            return Err(CacheError::SavePaused);
        }
        let bytes = match fetcher.fetch(start, end).await {
            Ok(b) => b,
            Err(FetchError::Expired) => self.refresh_and_fetch(start, end, allowed).await?,
            Err(e) => return Err(e.into()),
        };
        if bytes.len() as u64 != end - start + 1 {
            return Err(CacheError::Verify(format!(
                "chunk {i}: got {} bytes, expected {}",
                bytes.len(),
                end - start + 1
            )));
        }
        let written = hex(&Sha256::digest(&bytes));
        let digest = (i == 0).then(|| written.clone());
        if i == 0 {
            let mut early = self.head.lock().await;
            if early.as_ref().is_some_and(|e| !bytes.starts_with(e)) {
                // A player may already have the early bytes; serving a different file
                // now would splice two files together. Invalidate those streams (see
                // `head_epoch`), forget the head and keep nothing, so the next attempt
                // starts clean.
                *early = None;
                self.head_epoch
                    .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                drop(early);
                let mut s = self.state.lock().await;
                let identity = s.meta.identity.clone();
                s.restart(identity);
                write_meta(&self.cfg, &s.meta).await?;
                return Err(CacheError::IdentityChanged);
            }
        }
        if let Some(d) = &digest {
            let mut s = self.state.lock().await;
            if s.epoch != epoch {
                return Err(CacheError::IdentityChanged);
            }
            if s.meta
                .first_chunk_sha256
                .as_ref()
                .is_some_and(|known| known != d)
            {
                let identity = s.meta.identity.clone();
                s.restart(identity);
                write_meta(&self.cfg, &s.meta).await?;
                return Err(CacheError::IdentityChanged);
            }
        }
        // Hold the state while writing, so a restart can't land between the epoch
        // check and the write and leave old bytes in the new file.
        let mut s = self.state.lock().await;
        if s.epoch != epoch {
            return Err(CacheError::IdentityChanged);
        }
        // It is there, unless something deleted it. Then reads notice what else is missing.
        let mut f = tokio::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(false)
            .open(part_path(&self.cfg))
            .await?;
        f.seek(SeekFrom::Start(start)).await?;
        f.write_all(&bytes).await?;
        // The write runs in the background, and only `flush` reports that it failed (the
        // storage is full, say). `sync_data` alone would not.
        f.flush().await?;
        f.sync_data().await?;
        if digest.is_some() {
            s.meta.first_chunk_sha256 = digest;
        }
        s.meta.done[i] = true;
        s.meta.chunk_sha256[i] = Some(written);
        s.intact.insert(i);
        write_meta(&self.cfg, &s.meta).await?;
        Ok(())
    }

    /// Whether chunk `i`, kept from an earlier run, is still what was written.
    async fn is_intact(&self, meta: &Meta, i: usize, start: u64, end: u64) -> bool {
        let Some(want) = meta.chunk_sha256.get(i).cloned().flatten() else {
            return false;
        };
        let read = async {
            let mut f = tokio::fs::File::open(part_path(&self.cfg)).await?;
            f.seek(SeekFrom::Start(start)).await?;
            let mut buf = vec![0u8; (end - start + 1) as usize];
            f.read_exact(&mut buf).await?;
            std::io::Result::Ok(buf)
        };
        let intact = read.await.is_ok_and(|b| hex(&Sha256::digest(&b)) == want);
        if !intact {
            tracing::warn!(asset = %self.cfg.id, chunk = i, report = "recovered", code = "cache_damaged", "part of a kept song was damaged; fetching it again");
        }
        intact
    }

    /// Refreshes the source once. A different identity restarts the partial file;
    /// a second refusal stops.
    async fn refresh_and_fetch(
        &self,
        start: u64,
        end: u64,
        allowed: &(dyn Fn() -> bool + Sync),
    ) -> Result<Bytes, CacheError> {
        if !allowed() {
            return Err(CacheError::SavePaused);
        }
        let (identity, fetcher) = self.source.open().await?;
        {
            let mut s = self.state.lock().await;
            if identity != s.meta.identity {
                chunk_count(identity.content_length, s.meta.chunk_bytes)?;
                // The source now serves a different file. Adopt it, so the next attempt
                // fetches the new file instead of failing against the old identity
                // forever; this attempt still fails, because a player may hold bytes
                // of the old file.
                let part = tokio::fs::OpenOptions::new()
                    .write(true)
                    .open(part_path(&self.cfg))
                    .await?;
                part.set_len(identity.content_length).await?;
                s.restart(identity);
                s.fetcher = fetcher;
                write_meta(&self.cfg, &s.meta).await?;
                drop(s);
                *self.head.lock().await = None;
                self.head_epoch
                    .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                return Err(CacheError::IdentityChanged);
            }
            s.fetcher = fetcher.clone();
        }
        if !allowed() {
            return Err(CacheError::SavePaused);
        }
        match fetcher.fetch(start, end).await {
            Ok(b) => Ok(b),
            Err(FetchError::Expired) | Err(FetchError::Denied(_)) => Err(CacheError::Denied),
            Err(e) => Err(e.into()),
        }
    }
}

fn part_path(cfg: &AssetConfig) -> PathBuf {
    cfg.dir.join(format!("{}.part", cfg.id))
}

fn meta_path(cfg: &AssetConfig) -> PathBuf {
    cfg.dir.join(format!("{}.progress.json", cfg.id))
}

fn digest_path(cfg: &AssetConfig) -> PathBuf {
    cfg.dir.join(format!("{}.sha256", cfg.id))
}

/// The checksum in a published file's sidecar, unless it was published from another source.
/// Sidecars from before the source was noted hold only the checksum.
fn recorded_digest(sidecar: &str, identity: &AssetIdentity) -> Option<String> {
    let mut lines = sidecar.lines();
    let digest = lines.next()?.trim().to_owned();
    match lines.next() {
        Some(source) if source != identity.source_key => None,
        _ => Some(digest),
    }
}

/// SHA-256 of the whole file and of each of its chunks, read 1 MiB at a time.
async fn file_digest(
    path: &PathBuf,
    chunk_bytes: u64,
) -> Result<(String, Vec<String>), CacheError> {
    let mut f = tokio::fs::File::open(path).await?;
    let mut all = Sha256::new();
    let mut chunk = Sha256::new();
    let mut chunks = Vec::new();
    let mut left = chunk_bytes;
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let want = left.min(buf.len() as u64) as usize;
        let n = f.read(&mut buf[..want]).await?;
        if n == 0 {
            break;
        }
        all.update(&buf[..n]);
        chunk.update(&buf[..n]);
        left -= n as u64;
        if left == 0 {
            chunks.push(hex(&chunk.finalize_reset()));
            left = chunk_bytes;
        }
    }
    if left < chunk_bytes {
        chunks.push(hex(&chunk.finalize()));
    }
    Ok((hex(&all.finalize()), chunks))
}

fn final_path(cfg: &AssetConfig) -> PathBuf {
    cfg.dir.join(format!("{}.{}", cfg.id, cfg.extension))
}

async fn file_len(p: &PathBuf) -> Option<u64> {
    tokio::fs::metadata(p).await.ok().map(|m| m.len())
}

async fn write_meta(cfg: &AssetConfig, meta: &Meta) -> Result<(), CacheError> {
    let tmp = cfg.dir.join(format!("{}.progress.tmp", cfg.id));
    let raw = serde_json::to_vec(meta).map_err(|e| CacheError::Verify(e.to_string()))?;
    tokio::fs::write(&tmp, raw).await?;
    tokio::fs::rename(&tmp, meta_path(cfg)).await?;
    Ok(())
}

/// The checksum of a file, as in [`Asset::sha256`]. Reads all of it, so call it off the async
/// threads.
pub fn file_sha256(path: &std::path::Path) -> std::io::Result<String> {
    let mut sha = Sha256::new();
    std::io::copy(&mut std::fs::File::open(path)?, &mut sha)?;
    Ok(hex(&sha.finalize()))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
