use std::sync::Arc;

use async_trait::async_trait;
use bytes::Bytes;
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
    #[error("network error: {0}")]
    Network(String),
    #[error("unexpected response: {0}")]
    Protocol(String),
}

/// Fetches an inclusive byte range of one resolved stream.
#[async_trait]
pub trait ChunkFetcher: Send + Sync {
    async fn fetch(&self, start: u64, end: u64) -> Result<Bytes, FetchError>;
}

/// Resolves (or re-resolves) a stream. Called on open and once per expiry.
#[async_trait]
pub trait Source: Send + Sync {
    async fn open(&self) -> Result<(AssetIdentity, Arc<dyn ChunkFetcher>), FetchError>;
}

/// Plain HTTP fetcher using `Range` headers. The URL is never logged.
pub struct HttpFetcher {
    client: reqwest::Client,
    url: String,
    headers: Vec<(String, String)>,
}

impl HttpFetcher {
    pub fn new(client: reqwest::Client, url: String, headers: Vec<(String, String)>) -> Self {
        Self {
            client,
            url,
            headers,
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
        let mut req = self
            .client
            .get(&self.url)
            .header("Range", format!("bytes={start}-{end}"));
        for (k, v) in &self.headers {
            req = req.header(k, v);
        }
        let resp = req
            .send()
            .await
            .map_err(|e| FetchError::Network(e.without_url().to_string()))?;
        let status = resp.status().as_u16();
        let body = |r: reqwest::Response| async move {
            r.bytes()
                .await
                .map_err(|e| FetchError::Network(e.without_url().to_string()))
        };
        match status {
            206 => body(resp).await,
            // Server ignored the range and sent the whole file: slice it.
            200 => {
                let all = body(resp).await?;
                let (s, e) = (start as usize, (end as usize + 1).min(all.len()));
                if s >= e {
                    return Err(FetchError::Protocol(
                        "range past end of full response".into(),
                    ));
                }
                Ok(all.slice(s..e))
            }
            403 | 410 => Err(FetchError::Expired),
            401 => Err(FetchError::Denied(status)),
            500..=599 => Err(FetchError::Network(format!("HTTP {status}"))),
            _ => Err(FetchError::Protocol(format!("HTTP {status}"))),
        }
    }
}
