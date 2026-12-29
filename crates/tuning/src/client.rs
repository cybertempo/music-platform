//! Fetching AutoEq's published results, with copies kept on the device.
//!
//! Nothing is bundled with the app: only the index and the curves someone picks are
//! downloaded, so new models show up without an app update. The requests carry a file
//! path and nothing about the listener.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use sha2::{Digest, Sha256};
use tokio::io::AsyncReadExt;
use tokio::sync::Mutex;

use crate::curve::Curve;
use crate::db::{Database, Measurement, parse_csv, parse_graphic_eq};

pub const AUTOEQ: &str = "https://raw.githubusercontent.com/jaakkopasanen/AutoEq/master/results";

const USER_AGENT: &str = concat!("music-tuning/", env!("CARGO_PKG_VERSION"));
/// New models are added now and then; a week-old list is fine.
const INDEX_MAX_AGE: Duration = Duration::from_secs(7 * 24 * 60 * 60);
/// The index is under 1 MB and curves under 50 KB; anything larger isn't ours.
const MAX_BYTES: usize = 8 * 1024 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("couldn't reach the headphone database: {0}")]
    Network(String),
    #[error("the headphone database sent something unexpected")]
    Unexpected,
    /// Online lookups are off and there is no copy on this device.
    #[error("not on this device, and online lookups are off")]
    OnlineOff,
}

pub struct Client {
    http: reqwest::Client,
    base: String,
    dir: PathBuf,
    db: Mutex<Option<(Arc<Database>, SystemTime)>>,
}

impl Client {
    pub fn new(cache_dir: PathBuf) -> Result<Self, Error> {
        Self::with_base(AUTOEQ, cache_dir)
    }

    /// For tests: another server.
    pub fn with_base(base: &str, cache_dir: PathBuf) -> Result<Self, Error> {
        let http = reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(30))
            .build()
            .map_err(|e| Error::Network(e.to_string()))?;
        Ok(Self {
            http,
            base: base.trim_end_matches('/').to_owned(),
            dir: cache_dir,
            db: Mutex::new(None),
        })
    }

    /// Every measured model. An old copy is refreshed, and still used if that fails.
    pub async fn database(&self, online: bool) -> Result<Arc<Database>, Error> {
        // Held across the download, so two searches fetch it once.
        let mut slot = self.db.lock().await;
        let fresh = |at: SystemTime| at.elapsed().is_ok_and(|a| a < INDEX_MAX_AGE);
        if let Some((db, at)) = slot.as_ref()
            && (!online || fresh(*at))
        {
            return Ok(db.clone());
        }
        const INDEX: &str = "INDEX.md";
        let stored = self.stored(INDEX).await.and_then(|(text, at)| {
            let db = Database::parse(&text);
            (!db.is_empty()).then(|| (Arc::new(db), at))
        });
        if let Some((db, at)) = &stored
            && (!online || fresh(*at))
        {
            *slot = Some((db.clone(), *at));
            return Ok(db.clone());
        }
        if !online {
            return Err(Error::OnlineOff);
        }
        let fetched = match self.get(INDEX).await {
            Ok(Some(text)) => {
                let db = Database::parse(&text);
                if db.is_empty() {
                    Err(Error::Unexpected)
                } else {
                    self.store(INDEX, &text).await;
                    Ok(db)
                }
            }
            Ok(None) => Err(Error::Unexpected),
            Err(e) => Err(e),
        };
        match (fetched, stored) {
            (Ok(db), _) => {
                let db = Arc::new(db);
                *slot = Some((db.clone(), SystemTime::now()));
                Ok(db)
            }
            (Err(e), Some((db, _))) => {
                tracing::warn!("headphone list not refreshed: {e}");
                Ok(db)
            }
            (Err(e), None) => Err(e),
        }
    }

    /// One measurement's curve: how far the headphone is from neutral. Kept for good,
    /// so a pair picked once can be re-tuned offline.
    pub async fn curve(&self, m: &Measurement, online: bool) -> Result<Curve, Error> {
        let name = m.path.rsplit('/').next().unwrap_or_default();
        // The full numbers where published, else the EQ (crinacle's).
        type Parse = fn(&str) -> Option<Curve>;
        let files: [(String, Parse); 2] = [
            (format!("{}/{name}.csv", m.path), parse_csv),
            (
                format!("{}/{name}%20GraphicEQ.txt", m.path),
                parse_graphic_eq,
            ),
        ];
        for (path, parse) in &files {
            if let Some(c) = self.stored(path).await.and_then(|(t, _)| parse(&t)) {
                return Ok(c);
            }
        }
        if !online {
            return Err(Error::OnlineOff);
        }
        for (path, parse) in &files {
            if let Some(text) = self.get(path).await? {
                let c = parse(&text).ok_or(Error::Unexpected)?;
                self.store(path, &text).await;
                return Ok(c);
            }
        }
        Err(Error::Unexpected)
    }

    /// `None` if there is no such file.
    async fn get(&self, path: &str) -> Result<Option<String>, Error> {
        let net = |e: reqwest::Error| Error::Network(e.without_url().to_string());
        let mut r = self
            .http
            .get(format!("{}/{path}", self.base))
            .send()
            .await
            .map_err(net)?;
        if r.status() == reqwest::StatusCode::NOT_FOUND {
            return Ok(None);
        }
        if !r.status().is_success() {
            return Err(Error::Network(format!("HTTP {}", r.status().as_u16())));
        }
        let mut body = Vec::new();
        while let Some(chunk) = r.chunk().await.map_err(net)? {
            if body.len() + chunk.len() > MAX_BYTES {
                return Err(Error::Unexpected);
            }
            body.extend_from_slice(&chunk);
        }
        String::from_utf8(body)
            .map(Some)
            .map_err(|_| Error::Unexpected)
    }

    fn file(&self, path: &str) -> PathBuf {
        let hash: String = Sha256::digest(path.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        self.dir.join(hash)
    }

    async fn stored(&self, path: &str) -> Option<(String, SystemTime)> {
        let f = self.file(path);
        let file = tokio::fs::File::open(&f).await.ok()?;
        let at = file.metadata().await.ok()?.modified().ok()?;
        let mut text = String::new();
        // As little is believed of the disk as of the network.
        let mut file = file.take(MAX_BYTES as u64 + 1);
        file.read_to_string(&mut text).await.ok()?;
        (text.len() <= MAX_BYTES).then_some((text, at))
    }

    /// Best effort: without a copy it is downloaded again next time.
    async fn store(&self, path: &str, text: &str) {
        let f = self.file(path);
        // Its own name each time: the same file may be fetched twice at once.
        static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let part = f.with_extension(format!("{n}.part"));
        let done = async {
            tokio::fs::create_dir_all(&self.dir).await?;
            tokio::fs::write(&part, text).await?;
            tokio::fs::rename(&part, &f).await
        };
        if let Err(e) = done.await {
            let _ = tokio::fs::remove_file(&part).await;
            tracing::warn!("headphone data not kept: {e}");
        }
    }
}
