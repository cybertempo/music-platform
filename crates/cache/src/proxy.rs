//! Local HTTP proxy the player reads from.
//!
//! Binds to 127.0.0.1 on a random port and serves only registered handles
//! (`/a/<random token>`). A handle maps to an [`Asset`], never to a remote URL, and can
//! be revoked at any time. Range requests are served chunk by chunk, so a seek fetches
//! its chunk first.

use std::collections::{HashMap, VecDeque};
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex, MutexGuard};

use axum::Router;
use axum::body::Body;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use bytes::Bytes;
use tokio::task::JoinHandle;

use crate::asset::{Asset, CacheError};

#[derive(Debug, thiserror::Error)]
pub enum ProxyError {
    #[error("too many open handles (limit {0})")]
    Full(usize),
    #[error("could not create a handle token")]
    Token,
}

/// A registered asset: the URL to give the player and the token to revoke it with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Handle {
    pub token: String,
    pub url: String,
}

struct Registry {
    max: usize,
    assets: HashMap<String, Arc<Asset>>,
    order: VecDeque<String>,
    /// Why the last stream was cut off, and when.
    problem: Option<(std::time::Instant, Arc<CacheError>)>,
}

type Shared = Arc<Mutex<Registry>>;

pub struct Proxy {
    addr: SocketAddr,
    registry: Shared,
    task: JoinHandle<()>,
}

impl Proxy {
    /// Starts the proxy on 127.0.0.1 with a random port.
    pub async fn start(max_handles: usize) -> std::io::Result<Self> {
        let registry: Shared = Arc::new(Mutex::new(Registry {
            max: max_handles,
            assets: HashMap::new(),
            order: VecDeque::new(),
            problem: None,
        }));
        let app = Router::new()
            .route("/a/{token}", get(serve))
            .with_state(registry.clone());
        let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
        let addr = listener.local_addr()?;
        let task = tokio::spawn(async move {
            if let Err(e) = axum::serve(listener, app).await {
                tracing::warn!(error = %e, "local proxy stopped");
            }
        });
        Ok(Self {
            addr,
            registry,
            task,
        })
    }

    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    /// Registers an asset and returns its handle. Fails when the handle limit is reached.
    pub fn register(&self, asset: Arc<Asset>) -> Result<Handle, ProxyError> {
        let mut raw = [0u8; 16];
        getrandom::fill(&mut raw).map_err(|_| ProxyError::Token)?;
        let token: String = raw.iter().map(|b| format!("{b:02x}")).collect();
        let mut reg = lock(&self.registry);
        if reg.assets.len() >= reg.max {
            return Err(ProxyError::Full(reg.max));
        }
        reg.assets.insert(token.clone(), asset);
        reg.order.push_back(token.clone());
        let url = format!("http://{}/a/{token}", self.addr);
        Ok(Handle { token, url })
    }

    /// Revokes a handle. Later requests for it get 404. Returns whether it existed.
    pub fn revoke(&self, token: &str) -> bool {
        let mut reg = lock(&self.registry);
        reg.order.retain(|t| t != token);
        reg.assets.remove(token).is_some()
    }

    /// Why the last stream was cut off, if that was less than `within` ago. The player
    /// only sees its connection close.
    pub fn recent_problem(&self, within: std::time::Duration) -> Option<Arc<CacheError>> {
        let reg = lock(&self.registry);
        let (at, why) = reg.problem.as_ref()?;
        (at.elapsed() < within).then(|| why.clone())
    }

    pub fn forget_problem(&self) {
        lock(&self.registry).problem = None;
    }

    /// What the handle `token` serves.
    pub fn asset(&self, token: &str) -> Option<Arc<Asset>> {
        lock(&self.registry).assets.get(token).cloned()
    }

    pub fn open_handles(&self) -> usize {
        lock(&self.registry).assets.len()
    }
}

impl Drop for Proxy {
    fn drop(&mut self) {
        self.task.abort();
    }
}

fn lock(reg: &Shared) -> MutexGuard<'_, Registry> {
    reg.lock().unwrap_or_else(|e| e.into_inner())
}

/// What a `Range` header asks for, resolved against the asset length.
#[derive(Debug, PartialEq, Eq)]
enum RangeReq {
    /// No (or unsupported) range: send everything with 200.
    Full,
    /// Inclusive byte range, sent with 206.
    Part(u64, u64),
    /// Cannot be satisfied: 416.
    Unsatisfiable,
}

fn parse_range(value: Option<&str>, len: u64) -> RangeReq {
    let Some(spec) = value.and_then(|v| v.trim().strip_prefix("bytes=")) else {
        return RangeReq::Full;
    };
    if spec.contains(',') {
        // Multiple ranges are not used by players; send the whole file.
        return RangeReq::Full;
    }
    let Some((a, b)) = spec.split_once('-') else {
        return RangeReq::Unsatisfiable;
    };
    let (a, b) = (a.trim(), b.trim());
    if len == 0 {
        return RangeReq::Unsatisfiable;
    }
    match (a.parse::<u64>().ok(), b.parse::<u64>().ok()) {
        (Some(start), _) if start >= len => RangeReq::Unsatisfiable,
        (Some(start), None) if b.is_empty() => RangeReq::Part(start, len - 1),
        (Some(start), Some(end)) if end >= start => RangeReq::Part(start, end.min(len - 1)),
        (None, Some(n)) if a.is_empty() && n > 0 => RangeReq::Part(len.saturating_sub(n), len - 1),
        _ => RangeReq::Unsatisfiable,
    }
}

async fn serve(
    State(reg): State<Shared>,
    Path(token): Path<String>,
    headers: HeaderMap,
) -> Response {
    let asset = lock(&reg).assets.get(&token).cloned();
    let Some(asset) = asset else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let len = asset.len().await;
    let range = headers.get(header::RANGE).and_then(|v| v.to_str().ok());
    let (status, start, end) = match parse_range(range, len) {
        RangeReq::Full => (StatusCode::OK, 0, len.saturating_sub(1)),
        RangeReq::Part(s, e) => (StatusCode::PARTIAL_CONTENT, s, e),
        RangeReq::Unsatisfiable => {
            return (
                StatusCode::RANGE_NOT_SATISFIABLE,
                [(header::CONTENT_RANGE, format!("bytes */{len}"))],
            )
                .into_response();
        }
    };
    let body_len = if len == 0 { 0 } else { end - start + 1 };
    let chunk = asset.config().chunk_bytes;
    let head = asset.head_len().await;
    let mime = HeaderValue::from_str(&asset.config().mime)
        .unwrap_or(HeaderValue::from_static("application/octet-stream"));

    // Stream one chunk-aligned piece at a time; the first piece is the seek target.
    // A read from the very start first sends the small head piece, so playback can
    // begin before chunk 0 has fully arrived.
    // `epoch` is set once head bytes were sent; if it changes, those bytes were wrong.
    let stream = futures_util::stream::unfold(
        (asset, start, end + 1, None::<u64>, reg),
        move |(asset, pos, stop, epoch, reg)| async move {
            if pos >= stop || body_len == 0 {
                return None;
            }
            let next = if pos < head {
                head
            } else {
                ((pos / chunk) + 1) * chunk
            };
            let piece_end = next.min(stop);
            let (read, epoch) = if piece_end <= head {
                let before = asset.head_epoch();
                (asset.read_head(pos, piece_end - pos).await, Some(before))
            } else {
                let r = asset.read(pos, piece_end - pos).await;
                let r = match (r, epoch) {
                    (Ok(_), Some(e)) if asset.head_epoch() != e => Err(CacheError::IdentityChanged),
                    (r, _) => r,
                };
                (r, epoch)
            };
            match read {
                Ok(bytes) => Some((
                    Ok::<Bytes, Arc<CacheError>>(bytes),
                    (asset, piece_end, stop, epoch, reg),
                )),
                Err(e) => {
                    // What it means for the song is decided, and reported, by the engine.
                    tracing::warn!(report = "step", error = %e, "reading the stream failed");
                    let e = Arc::new(e);
                    lock(&reg).problem = Some((std::time::Instant::now(), e.clone()));
                    Some((Err(e), (asset, stop, stop, epoch, reg)))
                }
            }
        },
    );

    let mut resp = Response::new(Body::from_stream(stream));
    *resp.status_mut() = status;
    let h = resp.headers_mut();
    h.insert(header::CONTENT_TYPE, mime);
    h.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
    h.insert(header::CONTENT_LENGTH, HeaderValue::from(body_len));
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    if status == StatusCode::PARTIAL_CONTENT
        && let Ok(v) = HeaderValue::from_str(&format!("bytes {start}-{end}/{len}"))
    {
        h.insert(header::CONTENT_RANGE, v);
    }
    resp
}

#[cfg(test)]
mod tests {
    use super::{RangeReq, parse_range};

    #[test]
    fn ranges() {
        assert_eq!(parse_range(None, 100), RangeReq::Full);
        assert_eq!(parse_range(Some("bytes=0-9"), 100), RangeReq::Part(0, 9));
        assert_eq!(parse_range(Some("bytes=90-"), 100), RangeReq::Part(90, 99));
        assert_eq!(
            parse_range(Some("bytes=90-500"), 100),
            RangeReq::Part(90, 99)
        );
        assert_eq!(parse_range(Some("bytes=-10"), 100), RangeReq::Part(90, 99));
        assert_eq!(parse_range(Some("bytes=-500"), 100), RangeReq::Part(0, 99));
        assert_eq!(
            parse_range(Some("bytes=100-"), 100),
            RangeReq::Unsatisfiable
        );
        assert_eq!(parse_range(Some("bytes=9-3"), 100), RangeReq::Unsatisfiable);
        assert_eq!(parse_range(Some("bytes=-0"), 100), RangeReq::Unsatisfiable);
        assert_eq!(parse_range(Some("bytes=abc"), 100), RangeReq::Unsatisfiable);
        assert_eq!(parse_range(Some("bytes=0-1,5-6"), 100), RangeReq::Full);
        assert_eq!(parse_range(Some("items=0-1"), 100), RangeReq::Full);
        assert_eq!(parse_range(Some("bytes=0-"), 0), RangeReq::Unsatisfiable);
    }
}
