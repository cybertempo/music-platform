# music-platform

Personal, sideloaded, Rust-first music player and streaming app.
Flutter UI + `flutter_rust_bridge` 2.13 over a Cargo workspace.

## Layout

```text
crates/core          models, plugin traits, typed errors (no I/O, no runtime, no FRB)
crates/engine        registry, event bus, queue, stream resolution, owns its tokio runtime
crates/hub-protocol  versioned WebSocket messages shared with server/ (stub)
crates/tuning        headphone tuning: match measured headphones, or tune by ear
app/rust             FRB API crate: the only crate that knows about Dart; maps DTOs
app/lib              Flutter UI, PlayerBackend (media_kit), PlayerBridge
```

Planned: `source-local`, `downloads`, `eq` (Phase 2); `source-ytmusic` (rustypipe, metadata only),
`resolver-ytdlp` (desktop), `resolver-newpipe` (Android) (Phase 3); `hub-client`, `server/` (Phase 4).

## Features

Every feature is one line in `crates/core/src/feature.rs` and can be turned off without touching the
rest. How to add one: [docs/features.md](docs/features.md).

## Plugin contracts (`crates/core`)

| Trait | Job |
|---|---|
| `MusicSource` | Catalogue: search, track, album, artist, playlist, radio, lyrics. Never produces audio. |
| `StreamResolver` | `TrackId` → playable `ResolvedStream`. Chained by priority, falls back on `ExtractorOutdated`. Can self-update. |
| `PlaylistProvider` | Playlists not owned by a source (AI mixes, imports); entries may be unresolved text queries. |
| `AudioFilter` | Pure: state → labelled libmpv `lavfi` segments, composed by `compose_af`. Android has only FFmpeg's `equalizer`. |

Rust ↔ Dart: the engine sends `PlayerCommand`s; Dart's player reports `PlayerEvent`s. Every
command/event carries the queue entry id so late events from an old track are ignored. A
`Forbidden` player error triggers one re-resolve and resumes at the last position (expired URLs).

Why streams are separate from sources: Phase 0 (Dec 2026) showed rustypipe 0.11.4 browses
fine but its streams return HTTP 403; yt-dlp and NewPipeExtractor stream fine.

## Develop

```sh
cargo test --workspace && cargo clippy --workspace --all-targets
cd app
flutter_rust_bridge_codegen generate   # after changing app/rust/src/api
flutter analyze && flutter test
flutter test integration_test -d macos # or linux / an Android device id
flutter run -d macos
```

Licence: GPL-3.0-only (rustypipe is GPL-3.0).

Headphone measurements come from [AutoEq](https://github.com/jaakkopasanen/AutoEq) and the people who
measured them. They are downloaded when a listener picks a headphone; none are stored in this repository.
