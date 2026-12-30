use std::sync::Arc;

use async_trait::async_trait;
use bytes::{Buf, Bytes, BytesMut};
use serde::{Deserialize, Serialize};

/// What must stay the same for partial bytes to be joined after a refresh.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssetIdentity {
    /// Provider item plus format, e.g. `youtube:<video id>:251`.
    pub source_key: String,
    pub content_length: u64,
}

#[derive(Debug, thiserror::Error)]
pub enum FetchError {
    /// The link may have expired (HTTP 403 or 410). Refreshed once, then treated as denial.
    #[error("source link expired or refused")]
    Expired,
    #[error("access denied (HTTP {0})")]
    Denied(u16),
    /// HTTP 429. Asking again sooner than it says makes the block longer.
    #[error("asked too often (HTTP 429)")]
    RateLimited {
        retry_after: Option<std::time::Duration>,
    },
    #[error("network error: {0}")]
    Network(String),
    #[error("unexpected response: {0}")]
    Protocol(String),
}

/// Fetches an inclusive byte range of one resolved stream.
#[async_trait]
pub trait ChunkFetcher: Send + Sync {
    async fn fetch(&self, start: u64, end: u64) -> Result<Bytes, FetchError>;

    /// Like [`ChunkFetcher::fetch`], and passes the bytes on as they arrive, in order. What
    /// was passed on before a failure is good as far as it goes.
    async fn fetch_live(
        &self,
        start: u64,
        end: u64,
        arrived: &mut (dyn FnMut(Bytes) + Send),
    ) -> Result<Bytes, FetchError> {
        let all = self.fetch(start, end).await?;
        arrived(all.clone());
        Ok(all)
    }
}

/// Resolves (or re-resolves) a stream. Called on open and once per expiry.
#[async_trait]
pub trait Source: Send + Sync {
    async fn open(&self) -> Result<(AssetIdentity, Arc<dyn ChunkFetcher>), FetchError>;
}

/// A process-wide HTTP client (rustls), so connections are reused across assets.
pub fn http_client() -> reqwest::Client {
    static CLIENT: std::sync::OnceLock<reqwest::Client> = std::sync::OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .connect_timeout(std::time::Duration::from_secs(10))
                .read_timeout(std::time::Duration::from_secs(30))
                .build()
                .unwrap_or_default()
        })
        .clone()
}

/// How a byte range is asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RangeMode {
    /// `Range: bytes=a-b` header; expects 206 (a 200 full body is sliced).
    Header,
    /// `range=a-b` query parameter (YouTube's scheme); the 200 body is the range itself.
    Query,
}

/// Plain HTTP fetcher. The URL is never logged.
pub struct HttpFetcher {
    client: reqwest::Client,
    url: String,
    headers: Vec<(String, String)>,
    mode: RangeMode,
}

impl HttpFetcher {
    pub fn new(client: reqwest::Client, url: String, headers: Vec<(String, String)>) -> Self {
        Self::with_mode(client, url, headers, RangeMode::Header)
    }

    pub fn with_mode(
        client: reqwest::Client,
        url: String,
        headers: Vec<(String, String)>,
        mode: RangeMode,
    ) -> Self {
        Self {
            client,
            url,
            headers,
            mode,
        }
    }
}

impl std::fmt::Debug for HttpFetcher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("HttpFetcher { url: <redacted> }")
    }
}

#[async_trait]
impl ChunkFetcher for HttpFetcher {
    async fn fetch(&self, start: u64, end: u64) -> Result<Bytes, FetchError> {
        self.fetch_live(start, end, &mut |_| {}).await
    }

    async fn fetch_live(
        &self,
        start: u64,
        end: u64,
        arrived: &mut (dyn FnMut(Bytes) + Send),
    ) -> Result<Bytes, FetchError> {
        let mut req = match self.mode {
            RangeMode::Header => self
                .client
                .get(&self.url)
                .header("Range", format!("bytes={start}-{end}")),
            RangeMode::Query => {
                let sep = if self.url.contains('?') { '&' } else { '?' };
                self.client
                    .get(format!("{}{sep}range={start}-{end}", self.url))
            }
        };
        for (k, v) in &self.headers {
            req = req.header(k, v);
        }
        let resp = req
            .send()
            .await
            .map_err(|e| FetchError::Network(e.without_url().to_string()))?;
        let status = resp.status().as_u16();
        let retry_after = resp
            .headers()
            .get(reqwest::header::RETRY_AFTER)
            .and_then(|v| v.to_str().ok()?.trim().parse().ok())
            .map(std::time::Duration::from_secs);
        let len = end - start + 1;
        match status {
            206 => {
                if first_byte(&resp).is_some_and(|b| b != start) {
                    return Err(FetchError::Protocol("another range was sent".into()));
                }
                body(resp, 0, len, true, arrived).await
            }
            // With a range query the 200 body is exactly the range.
            200 if self.mode == RangeMode::Query => body(resp, 0, len, true, arrived).await,
            // Server ignored the range and sends the whole file: take the range from it.
            200 => body(resp, start, len, false, arrived).await,
            403 | 410 => Err(FetchError::Expired),
            401 => Err(FetchError::Denied(status)),
            429 => Err(FetchError::RateLimited { retry_after }),
            500..=599 => Err(FetchError::Network(format!("HTTP {status}"))),
            _ => Err(FetchError::Protocol(format!("HTTP {status}"))),
        }
    }
}

/// Where a 206 says its body starts, if it does.
fn first_byte(resp: &reqwest::Response) -> Option<u64> {
    let range = resp.headers().get("content-range")?.to_str().ok()?;
    range
        .trim()
        .strip_prefix("bytes")?
        .trim_start()
        .split('-')
        .next()?
        .parse()
        .ok()
}

/// Bytes `skip..skip + len` of the body. Never holds more than that in memory, however
/// much the server sends. With `exact`, a longer body is an error.
async fn body(
    mut resp: reqwest::Response,
    mut skip: u64,
    len: u64,
    exact: bool,
    arrived: &mut (dyn FnMut(Bytes) + Send),
) -> Result<Bytes, FetchError> {
    let mut out = BytesMut::new();
    loop {
        let piece = resp
            .chunk()
            .await
            .map_err(|e| FetchError::Network(e.without_url().to_string()))?;
        let Some(mut piece) = piece else { break };
        let skipped = skip.min(piece.len() as u64);
        piece.advance(skipped as usize);
        skip -= skipped;
        let room = len - out.len() as u64;
        if piece.len() as u64 > room {
            if exact {
                return Err(FetchError::Protocol("more was sent than asked for".into()));
            }
            piece.truncate(room as usize);
        }
        out.extend_from_slice(&piece);
        if !piece.is_empty() {
            arrived(piece);
        }
        if !exact && out.len() as u64 == len {
            break;
        }
    }
    if out.is_empty() {
        return Err(FetchError::Protocol("the range came back empty".into()));
    }
    Ok(out.freeze())
}
