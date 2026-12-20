//! Phase 0 / spike 1: does rustypipe 0.11.4 still work against YouTube Music today?
//!
//! Usage: cargo run -p ytm-spike --release -- "daft punk around the world"
//!
//! Each step prints PASS/FAIL so the result can be pasted back as-is.
//! Step 5 needs `ffmpeg` on PATH (rustypipe-downloader always remuxes through it);
//! step 4 does NOT, and is the path Android would have to use.

use std::{path::PathBuf, time::Instant};

use rustypipe::{client::RustyPipe, model::AudioFormat, param::StreamFilter};
use rustypipe_downloader::DownloaderBuilder;
use tokio::io::AsyncWriteExt;

const CHUNK: u64 = 1 << 20; // 1 MiB range requests avoid YouTube's per-connection throttling

#[tokio::main]
async fn main() {
    let query = std::env::args().skip(1).collect::<Vec<_>>().join(" ");
    let query = if query.is_empty() { "daft punk around the world".to_owned() } else { query };
    let out = PathBuf::from("spike-out");
    std::fs::create_dir_all(&out).unwrap();
    let mut failed = 0;

    // rustypipe caches client versions + deobfuscation JS here; keep it out of the repo.
    let rp = RustyPipe::builder().storage_dir(&out).build().expect("client");

    // 1. Search
    let t = Instant::now();
    let tracks = match rp.query().music_search_tracks(&query).await {
        Ok(r) => r.items.items,
        Err(e) => {
            println!("[FAIL] 1 search: {e}");
            std::process::exit(1);
        }
    };
    println!("[PASS] 1 search: {} tracks in {:?}", tracks.len(), t.elapsed());
    for t in tracks.iter().take(5) {
        let artists: Vec<_> = t.artists.iter().map(|a| a.name.as_str()).collect();
        println!("       {}  {} - {}  ({:?}s)", t.id, artists.join(", "), t.name, t.duration);
    }
    let Some(track) = tracks.first() else {
        println!("[FAIL] no results");
        std::process::exit(1);
    };

    // 2. Track details + lyrics (plain text only in rustypipe; synced lyrics need another source)
    match rp.query().music_details(&track.id).await {
        Ok(d) => match d.lyrics_id {
            Some(lid) => match rp.query().music_lyrics(&lid).await {
                Ok(l) => println!("[PASS] 2 lyrics: {} chars, footer {:?}", l.body.len(), l.footer),
                Err(e) => println!("[WARN] 2 lyrics fetch: {e}"),
            },
            None => println!("[WARN] 2 lyrics: none for this track"),
        },
        Err(e) => {
            failed += 1;
            println!("[FAIL] 2 details: {e}")
        }
    }

    // 3. Radio (auto-queue)
    match rp.query().music_radio_track(&track.id).await {
        Ok(p) => println!("[PASS] 3 radio: {} tracks", p.items.len()),
        Err(e) => {
            failed += 1;
            println!("[FAIL] 3 radio: {e}")
        }
    }

    // 4. Resolve stream + fetch it ourselves (no ffmpeg; the Android path)
    let t = Instant::now();
    let player = match rp.query().player(&track.id).await {
        Ok(p) => p,
        Err(e) => {
            println!("[FAIL] 4 player/resolve: {e}");
            std::process::exit(1);
        }
    };
    println!(
        "[PASS] 4a resolve: client {:?}, url expires in {}s, {} audio streams, {:?}",
        player.client_type,
        player.expires_in_seconds,
        player.audio_streams.len(),
        t.elapsed()
    );
    for (label, filter) in [
        ("opus/webm", StreamFilter::new().no_video().audio_formats([AudioFormat::Webm])),
        ("aac/m4a", StreamFilter::new().no_video().audio_formats([AudioFormat::M4a])),
    ] {
        let Some(s) = player.select_audio_stream(&filter) else {
            println!("[WARN] 4b {label}: no stream offered");
            continue;
        };
        println!(
            "       {label}: itag {} {:?} {} kbps, {} bytes, loudness {:?} dB",
            s.itag, s.codec, s.bitrate / 1000, s.size, s.loudness_db
        );
        println!("       url (for spike 2): {}", s.url);
        let ext = if label.starts_with("opus") { "webm" } else { "m4a" };
        let path = out.join(format!("{}-raw.{ext}", track.id));
        let t = Instant::now();
        match fetch_ranged(&s.url, s.size, &path).await {
            Ok(n) => println!("[PASS] 4b raw download {label}: {n} bytes in {:?} -> {}", t.elapsed(), path.display()),
            Err(e) => {
                failed += 1;
                println!("[FAIL] 4b raw download {label}: {e}")
            }
        }
    }

    // 5. rustypipe-downloader with tagging + cover (needs ffmpeg on PATH)
    let dl = DownloaderBuilder::new().rustypipe(&rp).audio_tag().crop_cover().build();
    let t = Instant::now();
    match dl
        .track(track)
        .stream_filter(StreamFilter::new().no_video())
        .to_file(out.join(format!("{}.opus", track.id)))
        .download()
        .await
    {
        Ok(r) => println!("[PASS] 5 downloader (tagged): {} in {:?}", r.dest.display(), t.elapsed()),
        Err(e) => println!("[WARN] 5 downloader: {e}  (expected if ffmpeg is not installed)"),
    }

    println!("\nRESULT: {}", if failed == 0 { "ALL CORE STEPS PASSED" } else { "SOME STEPS FAILED" });
}

async fn fetch_ranged(url: &str, size: u64, path: &PathBuf) -> Result<u64, Box<dyn std::error::Error>> {
    let http = reqwest::Client::new();
    let mut file = tokio::fs::File::create(path).await?;
    let mut pos = 0u64;
    while pos < size {
        let end = (pos + CHUNK).min(size) - 1;
        let resp = http.get(url).header("Range", format!("bytes={pos}-{end}")).send().await?;
        let status = resp.status();
        if !status.is_success() {
            return Err(format!("HTTP {status} at byte {pos}").into());
        }
        let bytes = resp.bytes().await?;
        if bytes.is_empty() {
            return Err("empty chunk".into());
        }
        file.write_all(&bytes).await?;
        pos += bytes.len() as u64;
    }
    file.flush().await?;
    Ok(pos)
}
