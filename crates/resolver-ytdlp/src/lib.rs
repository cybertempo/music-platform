//! Desktop [`StreamResolver`] backed by a warm yt-dlp worker.
//!
//! The worker is a small Python program ([`WORKER_PY`]) that imports yt-dlp once and then
//! answers one JSON request per line. Keeping it running avoids yt-dlp's start-up cost
//! (measured Dec 2026 on an Intel Mac: ~18 s cold, ~2 s warm, then 1.6-2.3 s per track with
//! the `visionos` client versus 5.5-6.1 s with the defaults).
//!
//! How the helper files get onto the machine (bundled Python, yt-dlp, Deno) is the
//! packaging's job; this crate only needs their paths in [`Config`].
//!
//! Stream URLs travel only over the worker's stdout pipe into [`ResolvedStream`]. They are
//! never logged: [`Format`] has a redacting `Debug`, and worker errors arrive with URLs
//! already stripped.

#![cfg_attr(test, allow(clippy::unwrap_used))]

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use async_trait::async_trait;
use music_core::{
    AudioCodec, AudioPreference, Container, Error, FetchStrategy, ResolvedStream, Result,
    StreamResolver, TrackId, UnavailableReason,
};
use serde::Deserialize;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader, Lines};
use tokio::process::{Child, Command};
use tokio::sync::Mutex;

/// The worker program. The app writes it next to its bundled Python and points
/// [`Config::worker_script`] at it.
pub const WORKER_PY: &str = include_str!("../worker/ytdlp_worker.py");

/// Sources whose track ids are YouTube video ids.
pub const YOUTUBE_SOURCES: [&str; 2] = ["ytmusic", "youtube"];

#[derive(Debug, Clone)]
pub struct Config {
    /// Python interpreter that has yt-dlp (and yt-dlp-ejs) installed.
    pub python: PathBuf,
    /// Path of [`WORKER_PY`] on disk.
    pub worker_script: PathBuf,
    /// yt-dlp's cache directory (player JS, challenge solutions).
    pub cache_dir: PathBuf,
    /// Folders put first on the worker's PATH, e.g. the bundled Deno's folder.
    pub extra_path: Vec<PathBuf>,
    /// yt-dlp player clients tried in order before yt-dlp's defaults.
    pub clients: Vec<String>,
    /// Time allowed for the worker to import yt-dlp. A first launch can be slow.
    pub start_timeout: Duration,
    /// Time allowed for one resolve, all clients included.
    pub request_timeout: Duration,
}

impl Config {
    pub fn new(python: PathBuf, worker_script: PathBuf, cache_dir: PathBuf) -> Self {
        Self {
            python,
            worker_script,
            cache_dir,
            extra_path: Vec::new(),
            clients: vec!["visionos".into()],
            start_timeout: Duration::from_secs(120),
            request_timeout: Duration::from_secs(60),
        }
    }
}

/// One audio-only format offered by the worker.
#[derive(Clone, Deserialize)]
pub struct Format {
    pub format_id: String,
    pub acodec: Option<String>,
    pub ext: Option<String>,
    pub abr: Option<f64>,
    pub filesize: Option<u64>,
    url: String,
    #[serde(default)]
    headers: std::collections::BTreeMap<String, String>,
}

impl std::fmt::Debug for Format {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Format")
            .field("format_id", &self.format_id)
            .field("acodec", &self.acodec)
            .field("ext", &self.ext)
            .field("abr", &self.abr)
            .field("filesize", &self.filesize)
            .field("url", &"<redacted>")
            .finish()
    }
}

#[derive(Deserialize)]
struct Ready {
    ready: bool,
    version: String,
}

#[derive(Deserialize)]
struct Reply {
    id: u64,
    ok: bool,
    #[serde(default)]
    client: Option<String>,
    #[serde(default)]
    formats: Vec<Format>,
    #[serde(default)]
    kind: Option<String>,
    #[serde(default)]
    message: Option<String>,
}

type Reader = Lines<BufReader<Box<dyn AsyncRead + Unpin + Send>>>;
type Writer = Box<dyn AsyncWrite + Unpin + Send>;

struct Worker {
    // Held so the process is killed when the worker is dropped (kill_on_drop).
    _child: Option<Child>,
    stdin: Writer,
    lines: Reader,
}

enum Transport {
    Process,
    #[cfg(test)]
    Fixed(std::sync::Mutex<Option<(Writer, Box<dyn AsyncRead + Unpin + Send>)>>),
}

pub struct YtDlpResolver {
    cfg: Config,
    transport: Transport,
    worker: Mutex<Option<Worker>>,
    version: std::sync::Mutex<Option<String>>,
    next_id: AtomicU64,
}

impl YtDlpResolver {
    pub fn new(cfg: Config) -> Self {
        Self {
            cfg,
            transport: Transport::Process,
            worker: Mutex::new(None),
            version: std::sync::Mutex::new(None),
            next_id: AtomicU64::new(1),
        }
    }

    fn extractor(&self) -> String {
        match self.version() {
            Some(v) => format!("yt-dlp/{v}"),
            None => "yt-dlp".into(),
        }
    }

    async fn start(&self) -> Result<Worker> {
        let (child, stdin, stdout): (Option<Child>, Writer, Box<dyn AsyncRead + Unpin + Send>) =
            match &self.transport {
                Transport::Process => {
                    let mut cmd = Command::new(&self.cfg.python);
                    cmd.arg("-I")
                        .arg(&self.cfg.worker_script)
                        .arg(&self.cfg.cache_dir)
                        .stdin(Stdio::piped())
                        .stdout(Stdio::piped())
                        .stderr(Stdio::null())
                        .kill_on_drop(true);
                    if !self.cfg.extra_path.is_empty() {
                        let old = std::env::var_os("PATH").unwrap_or_default();
                        let paths = self
                            .cfg
                            .extra_path
                            .iter()
                            .cloned()
                            .chain(std::env::split_paths(&old));
                        let joined: OsString = std::env::join_paths(paths)
                            .map_err(|e| Error::invalid(format!("bad helper path: {e}")))?;
                        cmd.env("PATH", joined);
                    }
                    #[cfg(windows)]
                    cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
                    let mut child = cmd.spawn().map_err(|e| {
                        if e.kind() == std::io::ErrorKind::NotFound {
                            Error::unsupported("yt-dlp helper is not installed")
                        } else {
                            Error::Internal {
                                message: format!("could not start the yt-dlp helper: {e}"),
                            }
                        }
                    })?;
                    let stdin = child
                        .stdin
                        .take()
                        .ok_or_else(|| internal("no worker stdin"))?;
                    let stdout = child
                        .stdout
                        .take()
                        .ok_or_else(|| internal("no worker stdout"))?;
                    (Some(child), Box::new(stdin), Box::new(stdout))
                }
                #[cfg(test)]
                Transport::Fixed(slot) => {
                    let (w, r) = slot
                        .lock()
                        .map_err(|_| internal("poisoned"))?
                        .take()
                        .ok_or_else(|| internal("fake worker already used"))?;
                    (None, w, r)
                }
            };
        let mut lines = BufReader::new(stdout).lines();
        let first = tokio::time::timeout(self.cfg.start_timeout, lines.next_line())
            .await
            .map_err(|_| Error::Network {
                message: "the yt-dlp helper took too long to start".into(),
            })?
            .map_err(Error::from)?
            .ok_or_else(|| internal("the yt-dlp helper exited during start-up"))?;
        let ready: Ready = serde_json::from_str(&first)
            .map_err(|_| internal("the yt-dlp helper sent an unexpected greeting"))?;
        if !ready.ready {
            return Err(internal("the yt-dlp helper did not become ready"));
        }
        tracing::info!(version = %ready.version, "yt-dlp helper ready");
        if let Ok(mut v) = self.version.lock() {
            *v = Some(ready.version);
        }
        Ok(Worker {
            _child: child,
            stdin,
            lines,
        })
    }

    /// Sends one request and waits for its reply. Replies to earlier, abandoned requests
    /// (a caller dropped mid-wait) are skipped by id.
    async fn ask(&self, video: &str) -> Result<Reply> {
        let mut guard = self.worker.lock().await;
        if guard.is_none() {
            *guard = Some(self.start().await?);
        }
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let req = serde_json::json!({ "id": id, "video": video, "clients": self.cfg.clients });
        let outcome = {
            let w = guard.as_mut().ok_or_else(|| internal("worker missing"))?;
            tokio::time::timeout(self.cfg.request_timeout, async {
                w.stdin.write_all(format!("{req}\n").as_bytes()).await?;
                w.stdin.flush().await?;
                loop {
                    let Some(line) = w.lines.next_line().await? else {
                        return Err(internal("the yt-dlp helper stopped"));
                    };
                    match serde_json::from_str::<Reply>(&line) {
                        Ok(r) if r.id == id => return Ok(r),
                        _ => continue,
                    }
                }
            })
            .await
        };
        match outcome {
            Ok(Ok(reply)) => Ok(reply),
            Ok(Err(e)) => {
                *guard = None; // restart next time
                Err(e)
            }
            Err(_) => {
                *guard = None; // kill the stuck worker
                Err(Error::Network {
                    message: "yt-dlp took too long to answer".into(),
                })
            }
        }
    }
}

fn internal(m: &str) -> Error {
    Error::Internal { message: m.into() }
}

/// An 11-character YouTube video id, or `None`.
pub fn video_id(track: &TrackId) -> Option<&str> {
    let local = track.local();
    let ok = YOUTUBE_SOURCES.contains(&track.source().as_str())
        && local.len() == 11
        && local
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    ok.then_some(local)
}

pub fn codec_of(acodec: Option<&str>) -> AudioCodec {
    match acodec.unwrap_or("") {
        "opus" => AudioCodec::Opus,
        c if c.starts_with("mp4a") || c == "aac" => AudioCodec::Aac,
        "mp3" => AudioCodec::Mp3,
        "flac" => AudioCodec::Flac,
        "vorbis" => AudioCodec::Vorbis,
        "alac" => AudioCodec::Alac,
        _ => AudioCodec::Other,
    }
}

pub fn container_of(ext: Option<&str>) -> Container {
    match ext.unwrap_or("") {
        "webm" => Container::Webm,
        "m4a" | "mp4" => Container::M4a,
        "ogg" | "opus" => Container::Ogg,
        "mp3" => Container::Mp3,
        "flac" => Container::Flac,
        _ => Container::Other,
    }
}

/// Picks the format closest to `pref`: preferred codec first, then the highest bitrate
/// within the cap, then a known file size (the cache needs the length). If nothing fits the
/// cap, the lowest bitrate is used rather than failing.
pub fn pick<'a>(formats: &'a [Format], pref: &AudioPreference) -> Option<&'a Format> {
    let rank = |f: &Format| {
        let c = codec_of(f.acodec.as_deref());
        pref.codecs
            .iter()
            .position(|p| *p == c)
            .unwrap_or(pref.codecs.len())
    };
    let abr = |f: &Format| f.abr.unwrap_or(0.0);
    let fits = |f: &Format| match (pref.max_bitrate_kbps, f.abr) {
        (Some(cap), Some(a)) => a <= f64::from(cap),
        _ => true,
    };
    let within: Vec<&Format> = formats.iter().filter(|f| fits(f)).collect();
    if within.is_empty() {
        return formats.iter().min_by(|a, b| abr(a).total_cmp(&abr(b)));
    }
    within.into_iter().min_by(|a, b| {
        rank(a)
            .cmp(&rank(b))
            .then(abr(b).total_cmp(&abr(a)))
            .then(b.filesize.is_some().cmp(&a.filesize.is_some()))
    })
}

/// Reads YouTube's `expire=<unix seconds>` query parameter.
pub fn expiry_ms(url: &str) -> Option<u64> {
    let query = url.split_once('?')?.1;
    query
        .split('&')
        .find_map(|kv| kv.strip_prefix("expire="))
        .and_then(|v| v.parse::<u64>().ok())
        .map(|s| s.saturating_mul(1000))
}

/// Maps the worker's error kind to the engine's typed error.
pub fn error_for(kind: &str, message: String, extractor: String) -> Error {
    let unavailable = |reason| Error::Unavailable { reason };
    match kind {
        "age_restricted" => unavailable(UnavailableReason::AgeRestricted),
        "private" => unavailable(UnavailableReason::Private),
        "removed" => unavailable(UnavailableReason::Removed),
        "premium_only" => unavailable(UnavailableReason::PremiumOnly),
        "region" => unavailable(UnavailableReason::Region),
        "unavailable" => unavailable(UnavailableReason::Other),
        "rate_limited" => Error::RateLimited {
            retry_after_ms: None,
        },
        "extractor" | "no_formats" => Error::ExtractorOutdated { extractor, message },
        "network" => Error::Network { message },
        "not_found" => Error::NotFound { what: message },
        _ => Error::Internal { message },
    }
}

#[async_trait]
impl StreamResolver for YtDlpResolver {
    fn id(&self) -> &str {
        "ytdlp"
    }

    fn handles(&self, track: &TrackId) -> bool {
        video_id(track).is_some()
    }

    async fn resolve(&self, track: &TrackId, pref: &AudioPreference) -> Result<ResolvedStream> {
        let video = video_id(track).ok_or_else(|| Error::not_found(track.to_string()))?;
        let reply = self.ask(video).await?;
        if !reply.ok {
            return Err(error_for(
                reply.kind.as_deref().unwrap_or("other"),
                reply.message.unwrap_or_default(),
                self.extractor(),
            ));
        }
        let f = pick(&reply.formats, pref).ok_or_else(|| Error::ExtractorOutdated {
            extractor: self.extractor(),
            message: "no audio formats".into(),
        })?;
        Ok(ResolvedStream {
            url: f.url.clone(),
            headers: f
                .headers
                .iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect(),
            codec: codec_of(f.acodec.as_deref()),
            container: container_of(f.ext.as_deref()),
            bitrate_kbps: f.abr.map(|a| a.round() as u32),
            content_length: f.filesize,
            expires_at_unix_ms: expiry_ms(&f.url),
            fetch: FetchStrategy::YOUTUBE,
            loudness_db: None,
            // `<extractor>/<client>/<format id>`: the format id keeps cache identities
            // (`youtube:<id>:<format>`) stable across refreshes.
            resolved_by: format!(
                "{}/{}/{}",
                self.extractor(),
                reply.client.as_deref().unwrap_or("default"),
                f.format_id
            ),
        })
    }

    async fn warm_up(&self) -> Result<()> {
        let mut guard = self.worker.lock().await;
        if guard.is_none() {
            *guard = Some(self.start().await?);
        }
        Ok(())
    }

    fn version(&self) -> Option<String> {
        self.version.lock().ok().and_then(|v| v.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use music_core::SourceId;
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

    fn fmt(id: &str, acodec: &str, ext: &str, abr: f64, size: Option<u64>) -> Format {
        Format {
            format_id: id.into(),
            acodec: Some(acodec.into()),
            ext: Some(ext.into()),
            abr: Some(abr),
            filesize: size,
            url: format!("https://example.invalid/{id}?a=1&expire=1700000000&sig=x"),
            headers: [("User-Agent".to_string(), "UA".to_string())].into(),
        }
    }

    fn youtube_formats() -> Vec<Format> {
        vec![
            fmt("139", "mp4a.40.5", "m4a", 48.8, Some(2_000_000)),
            fmt("140", "mp4a.40.2", "m4a", 129.5, Some(6_953_417)),
            fmt("249", "opus", "webm", 52.1, Some(2_400_000)),
            fmt("250", "opus", "webm", 68.0, Some(3_100_000)),
            fmt("251", "opus", "webm", 156.2, Some(8_859_337)),
        ]
    }

    fn track(src: &str, local: &str) -> TrackId {
        TrackId::new(SourceId::new(src).unwrap(), local).unwrap()
    }

    #[test]
    fn picks_best_preferred_codec() {
        let f = youtube_formats();
        assert_eq!(
            pick(&f, &AudioPreference::default()).unwrap().format_id,
            "251"
        );
        let aac = AudioPreference {
            codecs: vec![AudioCodec::Aac],
            max_bitrate_kbps: None,
            ..AudioPreference::default()
        };
        assert_eq!(pick(&f, &aac).unwrap().format_id, "140");
    }

    #[test]
    fn respects_bitrate_cap_and_degrades_gracefully() {
        let f = youtube_formats();
        let capped = AudioPreference {
            codecs: vec![AudioCodec::Opus],
            max_bitrate_kbps: Some(70),
            ..AudioPreference::default()
        };
        assert_eq!(pick(&f, &capped).unwrap().format_id, "250");
        let tiny = AudioPreference {
            codecs: vec![AudioCodec::Opus],
            max_bitrate_kbps: Some(10),
            ..AudioPreference::default()
        };
        assert_eq!(pick(&f, &tiny).unwrap().format_id, "139");
        assert!(pick(&[], &AudioPreference::default()).is_none());
    }

    #[test]
    fn prefers_known_size_on_ties() {
        let f = vec![
            fmt("a", "opus", "webm", 160.0, None),
            fmt("b", "opus", "webm", 160.0, Some(1)),
        ];
        assert_eq!(
            pick(&f, &AudioPreference::default()).unwrap().format_id,
            "b"
        );
    }

    #[test]
    fn parses_expiry() {
        assert_eq!(
            expiry_ms("https://x/v?a=1&expire=1700000000&b=2"),
            Some(1_700_000_000_000)
        );
        assert_eq!(expiry_ms("https://x/v?a=1"), None);
        assert_eq!(expiry_ms("https://x/v"), None);
    }

    #[test]
    fn maps_codecs_and_containers() {
        assert_eq!(codec_of(Some("mp4a.40.2")), AudioCodec::Aac);
        assert_eq!(codec_of(Some("opus")), AudioCodec::Opus);
        assert_eq!(codec_of(None), AudioCodec::Other);
        assert_eq!(container_of(Some("webm")), Container::Webm);
        assert_eq!(container_of(Some("m4a")), Container::M4a);
    }

    #[test]
    fn maps_errors() {
        let e = |k| error_for(k, "m".into(), "yt-dlp/x".into());
        assert_eq!(
            e("age_restricted"),
            Error::Unavailable {
                reason: UnavailableReason::AgeRestricted
            }
        );
        assert!(e("extractor").should_fall_back());
        assert!(e("rate_limited").should_fall_back());
        assert!(!e("private").should_fall_back());
        assert!(matches!(e("network"), Error::Network { .. }));
        assert!(matches!(e("weird"), Error::Internal { .. }));
    }

    #[test]
    fn video_ids() {
        assert_eq!(
            video_id(&track("ytmusic", "Jb6gcoR266U")),
            Some("Jb6gcoR266U")
        );
        assert_eq!(
            video_id(&track("youtube", "Jb6gcoR266U")),
            Some("Jb6gcoR266U")
        );
        assert_eq!(video_id(&track("local", "Jb6gcoR266U")), None);
        assert_eq!(video_id(&track("ytmusic", "short")), None);
        assert_eq!(video_id(&track("ytmusic", "Jb6gcoR26/U")), None);
    }

    #[test]
    fn debug_never_shows_urls() {
        let s = format!("{:?}", youtube_formats());
        assert!(!s.contains("example.invalid"));
        assert!(s.contains("<redacted>"));
    }

    /// A fake worker on an in-memory pipe: greets, then answers each request with
    /// `respond(request)` lines.
    fn fake(
        greeting: &'static str,
        respond: impl Fn(serde_json::Value) -> Vec<String> + Send + 'static,
    ) -> YtDlpResolver {
        let (engine_end, worker_end) = tokio::io::duplex(1 << 16);
        let (er, ew) = tokio::io::split(engine_end);
        let (wr, mut ww) = tokio::io::split(worker_end);
        tokio::spawn(async move {
            ww.write_all(greeting.as_bytes()).await.unwrap();
            let mut lines = BufReader::new(wr).lines();
            while let Ok(Some(l)) = lines.next_line().await {
                let req: serde_json::Value = serde_json::from_str(&l).unwrap();
                for out in respond(req) {
                    if ww.write_all(format!("{out}\n").as_bytes()).await.is_err() {
                        return;
                    }
                }
            }
        });
        let mut cfg = Config::new("python".into(), "worker.py".into(), "cache".into());
        cfg.request_timeout = Duration::from_millis(500);
        cfg.start_timeout = Duration::from_millis(500);
        YtDlpResolver {
            cfg,
            transport: Transport::Fixed(std::sync::Mutex::new(Some((Box::new(ew), Box::new(er))))),
            worker: Mutex::new(None),
            version: std::sync::Mutex::new(None),
            next_id: AtomicU64::new(1),
        }
    }

    const READY: &str = "{\"ready\": true, \"version\": \"2026.12.12\", \"ms\": 5}\n";

    fn ok_reply(id: u64) -> String {
        serde_json::json!({
            "id": id, "ok": true, "client": "visionos", "duration": 429,
            "formats": [
                {"format_id": "140", "acodec": "mp4a.40.2", "ext": "m4a", "abr": 129.5,
                 "filesize": 6953417, "url": "https://example.invalid/140?expire=1700000000",
                 "headers": {"User-Agent": "UA"}},
                {"format_id": "251", "acodec": "opus", "ext": "webm", "abr": 156.2,
                 "filesize": 8859337, "url": "https://example.invalid/251?expire=1700000000",
                 "headers": {"User-Agent": "UA"}}
            ]
        })
        .to_string()
    }

    #[tokio::test]
    async fn resolves_through_worker_and_skips_stray_lines() {
        let r = fake(READY, |req| {
            let id = req["id"].as_u64().unwrap();
            assert_eq!(req["video"], "Jb6gcoR266U");
            assert_eq!(req["clients"][0], "visionos");
            vec![
                "not json".into(),
                serde_json::json!({"id": id + 100, "ok": false}).to_string(),
                ok_reply(id),
            ]
        });
        let s = r
            .resolve(
                &track("ytmusic", "Jb6gcoR266U"),
                &AudioPreference::default(),
            )
            .await
            .unwrap();
        assert_eq!(s.codec, AudioCodec::Opus);
        assert_eq!(s.container, Container::Webm);
        assert_eq!(s.content_length, Some(8_859_337));
        assert_eq!(s.bitrate_kbps, Some(156));
        assert_eq!(s.expires_at_unix_ms, Some(1_700_000_000_000));
        assert_eq!(s.fetch, FetchStrategy::YOUTUBE);
        assert_eq!(s.resolved_by, "yt-dlp/2026.12.12/visionos/251");
        assert_eq!(r.version().as_deref(), Some("2026.12.12"));
    }

    #[tokio::test]
    async fn worker_errors_become_typed_errors() {
        let r = fake(READY, |req| {
            vec![
                serde_json::json!({"id": req["id"], "ok": false, "kind": "private",
                                   "message": "Private video"})
                .to_string(),
            ]
        });
        let e = r
            .resolve(
                &track("ytmusic", "Jb6gcoR266U"),
                &AudioPreference::default(),
            )
            .await
            .unwrap_err();
        assert_eq!(
            e,
            Error::Unavailable {
                reason: UnavailableReason::Private
            }
        );
    }

    #[tokio::test]
    async fn rejects_non_youtube_ids_without_asking() {
        let r = fake(READY, |_| panic!("worker must not be asked"));
        let e = r
            .resolve(&track("local", "song.flac"), &AudioPreference::default())
            .await
            .unwrap_err();
        assert!(matches!(e, Error::NotFound { .. }));
        assert!(!r.handles(&track("local", "song.flac")));
    }

    #[tokio::test]
    async fn silent_worker_times_out_and_is_dropped() {
        let r = fake(READY, |_| vec![]);
        let e = r
            .resolve(
                &track("ytmusic", "Jb6gcoR266U"),
                &AudioPreference::default(),
            )
            .await
            .unwrap_err();
        assert!(matches!(e, Error::Network { .. }));
        assert!(r.worker.lock().await.is_none());
    }

    #[tokio::test]
    async fn bad_greeting_is_an_error() {
        let r = fake("hello\n", |_| vec![]);
        assert!(r.warm_up().await.is_err());
    }

    #[test]
    fn worker_script_is_embedded() {
        assert!(WORKER_PY.contains("\"ready\": True"));
        assert!(WORKER_PY.contains("_redact"));
    }
}
