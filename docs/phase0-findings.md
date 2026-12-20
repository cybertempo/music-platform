# Phase 0 findings (Dec 2026)

| Spike | Result |
|---|---|
| rustypipe 0.11.4 (crates.io and upstream main `c93bafd`) | Search, lyrics, radio, stream lookup **pass**. Audio fetch **fails**: HTTP 403 on both formats; built-in downloader fails with "could not extract sig fn name". |
| yt-dlp 2026.12.12 + Deno | Opus and AAC downloads pass. Onefile build: ~22 s startup; onedir build (`yt-dlp_macos.zip`): 0.7 s. Warm Python worker: ~5.6 s/track default, 1.6–2.3 s with `player_client=visionos` (`web_music`, `ios` return no audio). JS challenge re-solved per track (~2.9 s). |
| NewPipeExtractor 0.27.1 (JVM) | 2–4 s per lookup; 5 audio formats; chunked fetch byte-identical to yt-dlp. Not yet tested on Android. |
| Fetching | Plain GET throttled to ~41 KB/s (≈2× Opus 160 kbps). 1 MiB `Range` chunks or `&range=` run at full speed. |
| media_kit 1.2.6 | Opus/WebM and AAC/M4A over HTTP, 10-band lavfi EQ via `af`, live `af-command`, seek, completion: pass (Linux, null audio). First audio ≈300 ms. |
| flutter_rust_bridge 2.13.0 | Sync, async (engine-owned tokio), Rust→Dart stream, crate as workspace member: pass (Linux). |

Decision: rustypipe for browsing only; streams via `StreamResolver` (yt-dlp desktop, NewPipeExtractor Android).

Other findings: rustypipe(+downloader) are GPL-3.0; rustypipe-downloader always shells out to ffmpeg; rustypipe lyrics are plain text only; Flutter 3.47+ deprecates `material.dart` for `package:material_ui`; `media_kit_libs_linux` downloads mimalloc from GitHub at build time.

Spikes live in `spikes/` (own workspace): `cd spikes && cargo run -p ytm-spike --release`.
