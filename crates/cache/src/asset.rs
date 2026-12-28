use std::io::SeekFrom;
use std::path::PathBuf;
use std::sync::Arc;

use bytes::Bytes;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};
use tokio::sync::Mutex;

use crate::fetch::{AssetIdentity, ChunkFetcher, FetchError, Source};

#[derive(Debug, thiserror::Error)]
pub enum CacheError {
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

impl Meta {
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

    /// Whether all of the audio at `path` is still what was written. Reads all of it.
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
}

impl Asset {
    /// Opens (or resumes) an asset. Saved progress is reused only if the source still
    /// has the same identity; otherwise the partial file restarts.
    pub async fn open(cfg: AssetConfig, source: Arc<dyn Source>) -> Result<Arc<Self>, CacheError> {
        if cfg.chunk_bytes == 0 {
            return Err(CacheError::Verify("chunk size must be positive".into()));
        }
        tokio::fs::create_dir_all(&cfg.dir).await?;
        let (identity, fetcher) = source.open().await?;
        let known = match tokio::fs::read(meta_path(&cfg)).await {
            Ok(raw) => serde_json::from_slice::<Meta>(&raw).ok(),
            Err(_) => None,
        };
        let another = known.as_ref().is_some_and(|m| m.identity != identity);
        let mut meta = known
            .filter(|m| m.identity == identity && m.chunk_bytes == cfg.chunk_bytes)
            .unwrap_or_else(|| Meta::fresh(identity.clone(), cfg.chunk_bytes));
        meta.chunk_sha256.resize(meta.done.len(), None);

        let fin = final_path(&cfg);
        let final_len = file_len(&fin).await;
        // A published file is trusted only if its checksum still matches the one
        // recorded when it was published (in the progress file, or the sidecar that
        // survives losing it). A same-length damaged file, or one published with no
        // checksum on record, is discarded and fetched again. So is one from another source.
        let verified = if final_len == Some(identity.content_length) && !another {
            let expected = match meta.sha256.clone() {
                Some(d) => Some(d),
                None => tokio::fs::read_to_string(digest_path(&cfg))
                    .await
                    .ok()
                    .and_then(|s| recorded_digest(&s, &identity)),
            };
            match expected {
                Some(want) => {
                    let (got, _) = file_digest(&fin, 0).await?;
                    if got == want {
                        meta.sha256 = Some(want);
                        true
                    } else {
                        tracing::warn!(asset = %cfg.id, "saved file is damaged; fetching it again");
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
            if final_len.is_some() {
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

    /// Reads `len` bytes at `offset`, fetching missing chunks first.
    pub async fn read(&self, offset: u64, len: u64) -> Result<Bytes, CacheError> {
        let (total, chunk, epoch) = {
            let s = self.state.lock().await;
            (s.meta.identity.content_length, s.meta.chunk_bytes, s.epoch)
        };
        if len == 0 {
            return Ok(Bytes::new());
        }
        let end = offset.checked_add(len).ok_or(CacheError::OutOfRange)?;
        if end > total {
            return Err(CacheError::OutOfRange);
        }
        for i in (offset / chunk)..=((end - 1) / chunk) {
            self.ensure_chunk(i as usize).await?;
        }
        let path = {
            let s = self.state.lock().await;
            if s.epoch != epoch {
                // The file changed while these chunks were filled, so the range could
                // mix the two files.
                return Err(CacheError::IdentityChanged);
            }
            if s.meta.published {
                final_path(&self.cfg)
            } else {
                part_path(&self.cfg)
            }
        };
        let mut f = tokio::fs::File::open(path).await?;
        f.seek(SeekFrom::Start(offset)).await?;
        let mut buf = vec![0u8; len as usize];
        f.read_exact(&mut buf).await?;
        Ok(Bytes::from(buf))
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
            if let Err(e) = this.ensure_chunk(0).await {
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

    /// Fills every missing chunk, verifies the length and publishes the file atomically.
    /// Returns the published path.
    pub async fn save(&self) -> Result<PathBuf, CacheError> {
        let saved = self.save_while(|| true).await?;
        saved.ok_or_else(|| CacheError::Verify("the save stopped".into()))
    }

    /// Like [`Self::save`], but asks `go_on` before each chunk it has to download.
    /// `None`: it was told to stop. What was downloaded stays for the next attempt.
    pub async fn save_while(
        &self,
        go_on: impl Fn() -> bool + Send,
    ) -> Result<Option<PathBuf>, CacheError> {
        let n = self.state.lock().await.meta.done.len();
        for i in 0..n {
            // The list can shrink when the source changes: `ensure_chunk` says so.
            let here = self.state.lock().await.meta.done.get(i).copied() == Some(true);
            if !here && !go_on() {
                return Ok(None);
            }
            self.ensure_chunk(i).await?;
        }
        let fin = final_path(&self.cfg);
        let (published, chunk_bytes, len) = {
            let s = self.state.lock().await;
            (
                s.meta.published,
                s.meta.chunk_bytes,
                s.meta.identity.content_length,
            )
        };
        if published {
            return Ok(Some(fin));
        }
        // Every chunk is on disk, so nothing writes the part file any more: hash it in
        // bounded reads without holding the state lock, so playback keeps reading.
        let part = part_path(&self.cfg);
        let on_disk = file_len(&part).await.unwrap_or(0);
        if on_disk != len {
            return Err(CacheError::Verify(format!(
                "length {on_disk} != expected {len}"
            )));
        }
        let (sha, first) = file_digest(&part, chunk_bytes.min(len)).await?;

        let mut s = self.state.lock().await;
        if s.meta.published {
            return Ok(Some(fin));
        }
        if s.meta.done.iter().any(|d| !d) || s.meta.identity.content_length != len {
            return Err(CacheError::IdentityChanged);
        }
        if s.meta
            .first_chunk_sha256
            .as_ref()
            .is_some_and(|f| *f != first)
        {
            return Err(CacheError::Verify("first chunk changed on disk".into()));
        }
        // Record the checksum before the file appears under its final name, so a crash
        // at any point leaves either an unpublished part file or a verifiable one.
        let record = format!("{sha}\n{}\n", s.meta.identity.source_key);
        tokio::fs::write(digest_path(&self.cfg), record).await?;
        s.meta.sha256 = Some(sha);
        write_meta(&self.cfg, &s.meta).await?;
        tokio::fs::rename(&part, &fin).await?;
        s.meta.published = true;
        write_meta(&self.cfg, &s.meta).await?;
        Ok(Some(fin))
    }

    async fn ensure_chunk(&self, i: usize) -> Result<(), CacheError> {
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
        let bytes = match fetcher.fetch(start, end).await {
            Ok(b) => b,
            Err(FetchError::Expired) => self.refresh_and_fetch(start, end).await?,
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
        let mut f = tokio::fs::OpenOptions::new()
            .write(true)
            .open(part_path(&self.cfg))
            .await?;
        f.seek(SeekFrom::Start(start)).await?;
        f.write_all(&bytes).await?;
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
            tracing::warn!(asset = %self.cfg.id, chunk = i, "damaged on disk; fetching it again");
        }
        intact
    }

    /// Refreshes the source once. A different identity restarts the partial file;
    /// a second refusal stops.
    async fn refresh_and_fetch(&self, start: u64, end: u64) -> Result<Bytes, CacheError> {
        let (identity, fetcher) = self.source.open().await?;
        {
            let mut s = self.state.lock().await;
            if identity != s.meta.identity {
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

/// SHA-256 of the whole file and of its first `first_len` bytes, read 1 MiB at a time.
async fn file_digest(path: &PathBuf, first_len: u64) -> Result<(String, String), CacheError> {
    let mut f = tokio::fs::File::open(path).await?;
    let mut all = Sha256::new();
    let mut first = Sha256::new();
    let mut seen: u64 = 0;
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf).await?;
        if n == 0 {
            break;
        }
        let chunk = &buf[..n];
        all.update(chunk);
        if seen < first_len {
            let take = ((first_len - seen) as usize).min(n);
            first.update(&chunk[..take]);
        }
        seen += n as u64;
    }
    Ok((hex(&all.finalize()), hex(&first.finalize())))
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

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
