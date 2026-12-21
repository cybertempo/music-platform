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
    /// MIME type the proxy reports.
    pub mime: String,
}

/// Ready chunks out of total, for "38 of 40 ready" style status.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Progress {
    pub done: usize,
    pub total: usize,
    pub published: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Meta {
    identity: AssetIdentity,
    chunk_bytes: u64,
    done: Vec<bool>,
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
            first_chunk_sha256: None,
            sha256: None,
            published: false,
        }
    }
}

struct State {
    meta: Meta,
    fetcher: Arc<dyn ChunkFetcher>,
}

/// One audio file being streamed, cached and possibly saved.
pub struct Asset {
    cfg: AssetConfig,
    source: Arc<dyn Source>,
    state: Mutex<State>,
    chunk_locks: Vec<Mutex<()>>,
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
        let mut meta = match tokio::fs::read(meta_path(&cfg)).await {
            Ok(raw) => serde_json::from_slice::<Meta>(&raw).ok(),
            Err(_) => None,
        }
        .filter(|m| m.identity == identity && m.chunk_bytes == cfg.chunk_bytes)
        .unwrap_or_else(|| Meta::fresh(identity.clone(), cfg.chunk_bytes));

        let final_len = file_len(&final_path(&cfg)).await;
        // Reconcile a crash between publishing the file and recording it.
        if final_len == Some(identity.content_length) {
            meta.published = true;
            meta.done.iter_mut().for_each(|d| *d = true);
        } else if meta.published {
            meta = Meta::fresh(identity.clone(), cfg.chunk_bytes);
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
        let chunk_locks = (0..meta.done.len()).map(|_| Mutex::new(())).collect();
        Ok(Arc::new(Self {
            cfg,
            source,
            state: Mutex::new(State { meta, fetcher }),
            chunk_locks,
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
        let (total, chunk) = {
            let s = self.state.lock().await;
            (s.meta.identity.content_length, s.meta.chunk_bytes)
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

    /// Fills every missing chunk, verifies the length and publishes the file atomically.
    /// Returns the published path.
    pub async fn save(&self) -> Result<PathBuf, CacheError> {
        let n = self.chunk_locks.len();
        for i in 0..n {
            self.ensure_chunk(i).await?;
        }
        let mut s = self.state.lock().await;
        let fin = final_path(&self.cfg);
        if s.meta.published {
            return Ok(fin);
        }
        let part = part_path(&self.cfg);
        let raw = tokio::fs::read(&part).await?;
        if raw.len() as u64 != s.meta.identity.content_length {
            return Err(CacheError::Verify(format!(
                "length {} != expected {}",
                raw.len(),
                s.meta.identity.content_length
            )));
        }
        if let Some(first) = &s.meta.first_chunk_sha256 {
            let first_len = (s.meta.chunk_bytes as usize).min(raw.len());
            if &hex(&Sha256::digest(&raw[..first_len])) != first {
                return Err(CacheError::Verify("first chunk changed on disk".into()));
            }
        }
        s.meta.sha256 = Some(hex(&Sha256::digest(&raw)));
        tokio::fs::rename(&part, &fin).await?;
        s.meta.published = true;
        write_meta(&self.cfg, &s.meta).await?;
        Ok(fin)
    }

    async fn ensure_chunk(&self, i: usize) -> Result<(), CacheError> {
        let lock = self.chunk_locks.get(i).ok_or(CacheError::OutOfRange)?;
        let _guard = lock.lock().await;
        let (start, end, fetcher) = {
            let s = self.state.lock().await;
            if s.meta.done[i] {
                return Ok(());
            }
            let start = i as u64 * s.meta.chunk_bytes;
            let end = (start + s.meta.chunk_bytes).min(s.meta.identity.content_length) - 1;
            (start, end, s.fetcher.clone())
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
        let digest = (i == 0).then(|| hex(&Sha256::digest(&bytes)));
        if let Some(d) = &digest {
            let mut s = self.state.lock().await;
            if s.meta
                .first_chunk_sha256
                .as_ref()
                .is_some_and(|known| known != d)
            {
                s.meta = Meta::fresh(s.meta.identity.clone(), s.meta.chunk_bytes);
                write_meta(&self.cfg, &s.meta).await?;
                return Err(CacheError::IdentityChanged);
            }
        }
        let mut f = tokio::fs::OpenOptions::new()
            .write(true)
            .open(part_path(&self.cfg))
            .await?;
        f.seek(SeekFrom::Start(start)).await?;
        f.write_all(&bytes).await?;
        f.sync_data().await?;
        let mut s = self.state.lock().await;
        if digest.is_some() {
            s.meta.first_chunk_sha256 = digest;
        }
        s.meta.done[i] = true;
        write_meta(&self.cfg, &s.meta).await?;
        Ok(())
    }

    /// Refreshes the source once. A different identity restarts the partial file;
    /// a second refusal stops.
    async fn refresh_and_fetch(&self, start: u64, end: u64) -> Result<Bytes, CacheError> {
        let (identity, fetcher) = self.source.open().await?;
        {
            let mut s = self.state.lock().await;
            if identity != s.meta.identity {
                s.meta = Meta::fresh(s.meta.identity.clone(), s.meta.chunk_bytes);
                write_meta(&self.cfg, &s.meta).await?;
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
