//! Live end-to-end check against real YouTube: resolve with the warm worker, then stream
//! and save through the shared cache and local proxy. Ignored by default (needs network and
//! the helper files). Run on a machine with the helpers:
//!
//! ```text
//! YTDLP_PYTHON=/path/to/venv/bin/python YTDLP_DENO_DIR=/path/to/deno-folder \
//!   cargo test -p resolver-ytdlp --test live -- --ignored --nocapture
//! ```
//! Optional: `YTDLP_LIVE_OUT=<dir>` keeps the saved files for listening or decoding.
//! Prints sizes, formats, status codes and timings. Never prints stream URLs.

#![allow(clippy::unwrap_used)]

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use async_trait::async_trait;
use music_cache::{
    Asset, AssetConfig, AssetIdentity, ChunkFetcher, FetchError, HttpFetcher, Proxy, Source,
};
use music_core::{AudioCodec, AudioPreference, SourceId, StreamResolver, TrackId};
use resolver_ytdlp::{Config, WORKER_PY, YtDlpResolver};

/// Adapts the resolver to the cache: every (re)open resolves again.
struct Resolving {
    resolver: Arc<YtDlpResolver>,
    track: TrackId,
    pref: AudioPreference,
    client: reqwest::Client,
}

#[async_trait]
impl Source for Resolving {
    async fn open(&self) -> Result<(AssetIdentity, Arc<dyn ChunkFetcher>), FetchError> {
        let s = self
            .resolver
            .resolve(&self.track, &self.pref)
            .await
            .map_err(|e| FetchError::Network(e.to_string()))?;
        let format = s.resolved_by.rsplit('/').next().unwrap_or("?").to_string();
        let len = s
            .content_length
            .ok_or_else(|| FetchError::Protocol("unknown length".into()))?;
        let identity = AssetIdentity {
            source_key: format!("youtube:{}:{format}", self.track.local()),
            content_length: len,
        };
        Ok((
            identity,
            Arc::new(HttpFetcher::new(self.client.clone(), s.url, s.headers)),
        ))
    }
}

fn env_path(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).map(PathBuf::from)
}

#[tokio::test]
#[ignore = "needs network and the yt-dlp helpers"]
async fn real_youtube_through_cache_and_proxy() {
    let python = env_path("YTDLP_PYTHON").expect("set YTDLP_PYTHON");
    let work = tempfile::tempdir().unwrap();
    let script = work.path().join("ytdlp_worker.py");
    std::fs::write(&script, WORKER_PY).unwrap();
    let mut cfg = Config::new(python, script, work.path().join("ytdlp-cache"));
    if let Some(deno) = env_path("YTDLP_DENO_DIR") {
        cfg.extra_path.push(deno);
    }
    let resolver = Arc::new(YtDlpResolver::new(cfg));

    let t = Instant::now();
    resolver.warm_up().await.unwrap();
    println!(
        "warm_up: {} ms, {}",
        t.elapsed().as_millis(),
        resolver.version().unwrap_or_default()
    );

    let proxy = Proxy::start(4).await.unwrap();
    let client = reqwest::Client::new();
    let keep = env_path("YTDLP_LIVE_OUT");

    let cases = [
        ("Jb6gcoR266U", AudioCodec::Opus, "webm", "audio/webm"),
        ("Jb6gcoR266U", AudioCodec::Aac, "m4a", "audio/mp4"),
        ("khnokW3Mw24", AudioCodec::Opus, "webm", "audio/webm"),
    ];
    for (video, codec, ext, mime) in cases {
        let track = TrackId::new(SourceId::new("ytmusic").unwrap(), video).unwrap();
        let pref = AudioPreference {
            codecs: vec![codec],
            max_bitrate_kbps: None,
            ..AudioPreference::default()
        };

        let t = Instant::now();
        let s = resolver.resolve(&track, &pref).await.unwrap();
        println!(
            "\n{video} {codec:?}: resolved in {} ms by {}, {:?} kbps, {:?} bytes, expires set: {}",
            t.elapsed().as_millis(),
            s.resolved_by,
            s.bitrate_kbps,
            s.content_length,
            s.expires_at_unix_ms.is_some()
        );
        assert_eq!(s.codec, codec);
        let len = s.content_length.unwrap();

        let source = Arc::new(Resolving {
            resolver: resolver.clone(),
            track: track.clone(),
            pref: pref.clone(),
            client: client.clone(),
        });
        let dir = work.path().join(format!("{video}-{ext}"));
        std::fs::create_dir_all(&dir).unwrap();
        let t = Instant::now();
        let asset = Asset::open(
            AssetConfig {
                dir: dir.clone(),
                id: format!("{video}-{ext}"),
                extension: ext.into(),
                chunk_bytes: 1 << 20,
                head_bytes: music_cache::HEAD_BYTES,
                mime: mime.into(),
            },
            source,
        )
        .await
        .unwrap();
        println!(
            "  asset open (resolves again): {} ms",
            t.elapsed().as_millis()
        );

        // Seek first: a 64 KiB read from the middle, through the proxy, like a player would.
        let handle = proxy.register(asset.clone()).unwrap();
        let mid = len / 2;
        let t = Instant::now();
        let r = client
            .get(&handle.url)
            .header("Range", format!("bytes={mid}-{}", mid + 65_535))
            .send()
            .await
            .unwrap();
        let status = r.status().as_u16();
        let accept = r
            .headers()
            .get("accept-ranges")
            .map(|v| v.to_str().unwrap_or("").to_string());
        let got = r.bytes().await.unwrap().len();
        println!(
            "  proxy seek to middle: HTTP {status}, {got} bytes, accept-ranges {accept:?}, {} ms",
            t.elapsed().as_millis()
        );
        assert_eq!(status, 206);
        assert_eq!(got, 65_536);

        let t = Instant::now();
        let path = asset.save().await.unwrap();
        let secs = t.elapsed().as_secs_f64();
        let on_disk = std::fs::metadata(&path).unwrap().len();
        println!(
            "  saved: {on_disk} bytes in {secs:.1} s ({:.0} KB/s), progress {:?}",
            on_disk as f64 / 1024.0 / secs,
            asset.progress().await
        );
        assert_eq!(on_disk, len);

        // The whole file through the proxy must equal the saved file.
        let t = Instant::now();
        let r = client.get(&handle.url).send().await.unwrap();
        let status = r.status().as_u16();
        let body = r.bytes().await.unwrap();
        println!(
            "  proxy full read: HTTP {status}, {} bytes, {} ms",
            body.len(),
            t.elapsed().as_millis()
        );
        assert_eq!(status, 200);
        assert_eq!(body.as_ref(), std::fs::read(&path).unwrap().as_slice());
        assert!(proxy.revoke(&handle.token));

        if let Some(out) = &keep {
            std::fs::create_dir_all(out).unwrap();
            std::fs::copy(&path, out.join(format!("{video}.{ext}"))).unwrap();
        }
    }
}
