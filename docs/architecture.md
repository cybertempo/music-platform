# Architecture

Xendale is a Rust engine with a Flutter app around it. Rust decides *what* plays and keeps all the
data. Flutter draws the screens, runs the audio player and talks to the phone.

```mermaid
flowchart TB
  subgraph flutter["Flutter"]
    UI["packages/ui<br/>screens"]
    API["packages/app_api<br/>the contract: reads and commands"]
    Shell["app/lib<br/>adapter, player, Android services"]
  end
  subgraph rust["Rust"]
    Bridge["app/rust<br/>bridge and plugin list"]
    Engine["crates/engine<br/>queue, playback decisions, home"]
    Core["crates/core<br/>models and plugin traits"]
    Plugins["sources and resolvers"]
    Services["cache, library, recommend,<br/>enricher, tuning"]
  end
  UI --> API
  Shell -- implements --> API
  Shell -- flutter_rust_bridge --> Bridge
  Bridge --> Engine
  Bridge --> Plugins
  Bridge --> Services
  Engine --> Services
  Engine --> Core
  Plugins --> Core
```

## Who owns what

| Rust engine | Flutter app |
|---|---|
| Queue, shuffle, repeat, radio | The media_kit player (libmpv) and its real position |
| Which stream to play, retries, skipping | Notification, lock screen, headset buttons, audio focus |
| Library, history, settings, saved songs | Screens |
| Stream cache and its local proxy | Folder picker, permissions, update installer |

Rust sends `PlayerCommand`s (load, play, seek, set filters). Flutter reports `PlayerEvent`s (state,
position, ended, error). Each event about a song carries its queue entry ID, so a late event from
the previous song is recognised and dropped.

## The crates

| Crate | Job |
|---|---|
| `core` | Models, plugin traits, typed errors, the feature list. No I/O, no runtime, no platform code. |
| `engine` | Queue, playback decisions, plugin registry, event bus, home, radio. Owns the tokio runtime. |
| `cache` | Streams in chunks to disk and serves them to the player from `127.0.0.1`. |
| `library` | SQLite: likes, blocks, playlists, downloads, history, settings. |
| `recommend` | Scores and mixes songs for the listener. No network and no AI model. |
| `enricher` | Lyrics (LRCLIB) and credits (MusicBrainz). |
| `tuning` | Headphone tuning, listening test, hearing check, loudness estimate. |
| `source-ytmusic` | YouTube Music catalogue, through rustypipe. Never fetches audio. |
| `source-local` | The listener's own folders: scanning, tags, and playing the files. |
| `resolver-host` | YouTube audio on Android, by asking NewPipeExtractor in the Android app. |
| `resolver-ytdlp` | YouTube audio on desktop, through a running yt-dlp worker. |
| `hub-protocol` | Message shapes for a future self-hosted hub. Nothing uses it yet. |

`app/rust` is the only crate that knows about Flutter. It turns engine types into bridge types and
decides which plugins are registered.

## Plugins

Plugins are compiled in, not loaded while running. Each implements a trait from `crates/core`:

| Trait | Job |
|---|---|
| `MusicSource` | Describes music: search, albums, artists, playlists, radio, home rows. Never produces audio. |
| `StreamResolver` | Turns a track ID into something playable. Tried in priority order. |
| `PlaylistProvider` | Playlists that don't belong to a source. No provider exists yet. |
| `AudioFilter` | Turns its own state into player filters. |

A new one needs a line in `crates/core/src/feature.rs` and a `with_*` call where the registry is
built (`app/rust/src/plugins.rs` or `app/rust/src/api/engine.rs`). See
[Features are plug and play](features.md).

## What happens when you tap a song

1. The screen sends a command through `app_api`. The adapter (`app/lib/api`) passes it to Rust.
2. The engine replaces the queue and claims playback in one step (`crates/engine/src/steps.rs`). The
   claim gives out a token.
3. It finds the audio, in this order: a stream already looked up for this entry, a saved copy,
   then the resolvers.
4. YouTube audio goes through the cache, which fetches 1 MiB pieces and hands the player a
   `127.0.0.1` address. The first 256 KiB are passed on early, so the music starts sooner.
5. The engine checks its token. If the listener chose something else meanwhile, the work is dropped.
   Otherwise the player gets a `Load` command.
6. After 30 seconds of real listening, the song is written to the history.

Saving a song uses the same cache, so a song that is already playing isn't downloaded twice.

### When it fails

- A stream lookup that fails for a passing reason is tried once more after 1.5 seconds.
- A stream that breaks while playing, such as an expired link or a dropped connection, is looked up
  again and resumes at the same place. There are up to four tries, after 0.25, 2, 5 and 10 seconds, and
  the count starts over after 10 seconds of music. Local and saved files get one try, and files that
  can't be decoded get none. The code is in `crates/engine/src/trouble.rs`.
- A stream that ends long before the song does counts as broken, not finished.
- Only one recovery runs at a time. It is dropped when the music comes back by itself, or when the
  listener pauses, skips, presses Play or chooses something else.
- A song that can't be played at all is skipped, up to three in a row.
- Anything else ends in a visible error with a Retry button. Playback should never stay stuck on
  loading. The known exceptions are in [Feature status](status.md).

## The screens

`packages/ui` may import only Flutter and `packages/app_api`, and CI checks that nothing outside
`app/` imports it. So the whole look can be replaced without touching the engine.

- [The UI contract](ui-contract.md) lists every stream and command. Names for later features exist
  already and answer `unsupported`.
- Screens are built from blocks in named slots. `Luma(overrides: {...})` swaps any one of them.
- `FakeAppApi` stands in for the engine in previews and tests.
- `UiCapability` hides controls whose commands don't work yet.

## Data on disk

| Path | Contents |
|---|---|
| `<data>/library.db` | The library |
| `<data>/library.db.v<N>.bak` | A copy made before the library is upgraded |
| `<data>/offline/` | Saved songs |
| `<data>/local-folders.json` | The music folders added |
| `<data>/install_id` | Random ID for this installation |
| `<data>/crash/` | The last error of each kind, and the last 40 playback problems |
| `<cache>/` | Streamed songs (2 GiB limit), covers from local files, extractor caches |

Database changes are numbered migrations in `crates/library/src/schema.rs`. A released migration is
never edited. An older app refuses a library written by a newer one instead of damaging it.

## Sound

Filters from every feature are joined by `compose_af` in `crates/core/src/filter.rs` into one filter
graph. Two limits come from the player's Android build:

- Only FFmpeg's `equalizer` filter exists there, so everything is built from it.
- All filters must share one graph. With two, the song plays silently.

With no filter active, the audio isn't touched.

## Rules the code keeps

- Stream addresses are never stored, logged or shown to the screens.
- YouTube is contacted only by the listener's own device, never by a server.
- Every ID names its source, such as `ytmusic:…` or `local:…`. The same song from two sources stays
  two tracks.
- Queue edits carry the revision they were based on. A stale edit is refused, not guessed at.
- Errors are typed (`crates/core/src/error.rs`). Code decides by the kind, never by the text.
- `unsafe` Rust is forbidden across the workspace.
