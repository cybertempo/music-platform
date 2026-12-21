# UI contract

The UI is a separate, swappable package. This file is the only thing it may rely on.
Whoever builds the UI (Codex or anyone else) builds against this contract and nothing else.
The engine side (Rust core, bridge, player backend) implements it.

Status: draft v0.3, 2026-12-21. Changes to this file go through a pull request and bump the version.

## Packages and the dependency rule

```
app/                 shell: starts the engine, wires app_api to the bridge, picks the skin
packages/app_api/    pure Dart: the models and interfaces below; no Flutter, no bridge imports
packages/app_api/testing/  FakeAppApi with sample songs, for previews and widget tests
packages/ui/         the UI: tokens, components, slot-based blocks, layouts
```

- `ui` may import `flutter` and `app_api` only. It never imports `app/`, generated bridge code or Rust types.
- Nothing outside `app/` imports `ui`. CI fails the build if either rule is broken.
- Every block must render with `FakeAppApi`, so it can be previewed and tested alone.

## Rules

- The engine owns all real state. The UI renders snapshots and sends commands; it never keeps its own copy of the queue.
- Every command carries a `commandId` and gets `Ack` or `Rejected(reason)`. Queue edits carry the `expectedRevision`; a stale one is rejected, and the UI shows the new snapshot.
- Position updates are sampled with a timestamp; the UI interpolates between them.
- No stream URLs, tokens or file paths ever reach the UI. Artwork comes as an opaque image handle.
- Errors arrive as typed codes plus a short message. The UI decides wording and layout.
- Text keeps the original script; a romanized form is supplied separately when known.

## Read side (streams with a current value)

| Stream | Contents |
| --- | --- |
| `playback` | status (idle, loading, buffering, playing, paused, ended, error), current entry ID, track, position ms + sampled-at time, duration ms, output route name, error code |
| `queue` | revision, entries (entry ID, track, origin: manual, radio, linked, fallback; pinned flag; recommendation reason if any), current index, repeat (off, one, all, count N), shuffle on/off, end behaviour (stop, continue radio, play fallback playlist) |
| `search` | query, results grouped by recording (versions: live, cover, remix, video), per-source status, loading flag, has-more |
| `library` | playlists, folders, Listen Later, tags (from M2) |
| `downloads` | playlist tiles only: Offline Library first (computed: every verified track), then each downloaded playlist; per tile ready/total ("38 of 40 ready"), missing items with reasons; per track: ready, partial, queued, failed + reason, pin reasons (manual, playlist IDs, automatic); storage used and limit |
| `offlineExtras(trackId)` | per extra saved with the song: artwork, lyrics, metadata and credits, analysis and waveform overview, offline radio features, artist and album info; each ready, missing (with reason) or turned off; storage used per extra. Audio readiness never waits on extras |
| `importPreview` | link type (song, playlist, both), source, title, artwork, owner, item count, available/unavailable rows with reasons, duplicates against the library, suggested local name |
| `passages(trackId)` | saved regions: ID, start ms, end ms, kind (pulse region, favourite), favourite tags (melody, voice, rhythm, feeling), version/time base |
| `pulse` | mode (off, periodic, intelligent), cycle s, depth dB, active cue source (manual region, detected section, steady) |
| `eq` | enabled, active profile (preset name or custom), 10 band gains, preamp dB, auto headroom, bypass, per-output profile |
| `sources` | per source: browsing up/down, audio up/down, short status message |
| `session` | private mode on/off, mix ratio (familiar %), sleep timer remaining |
| `connectivity` | online, offline, or limited (network up but a source unreachable); last change time |
| `lyrics(trackId)` | none, plain text, or synced lines (start ms, text, optional second line for romanization or translation); source label; offset ms |

`TrackView`: track ID, title, romanized title (optional), artists, album, artwork handle, duration ms,
source label, version label, availability (available, offline only, unavailable + reason), offline state,
liked (true/false), in Listen Later (from M2).

## Commands

| Area | Commands |
| --- | --- |
| Playback | `play(trackId or entryId)`, `pause`, `resume`, `seek(ms)`, `next`, `previous` |
| Queue | `playNext(trackId)`, `addToQueue(trackIds)`, `remove(entryId)`, `move(entryId, toIndex)`, `setRepeat`, `setShuffle`, `setEndBehaviour`, `clearAutoplay` |
| Search | `search(query, kind)`, `loadMore`, `openLink(text)` |
| Save | `save(trackId)`, `unsave(trackId)`, `cancelSave(trackId)`, `savePlaylist(playlistId)`, `unsavePlaylist(playlistId)` (keeps other pins), `retryMissing(playlistId)`, `setOfflineExtra(kind, on, applyToExisting)` (all on by default; off can delete saved copies, on can fetch for past downloads) |
| Import | `previewImport(link, kindHint)`, `addImportToLibrary(previewId, localName)` (saves references only, never downloads), `refreshImport(playlistId)` |
| Passages | `savePassage(trackId, startMs, endMs, kind, tags)`, `updatePassage(passageId, startMs, endMs)`, `removePassage(passageId)`, `previewPassage(trackId, startMs, endMs)` (restores position and state after) |
| Pulse | `setPulseMode(off, periodic, intelligent)`, `setPulsePeriodic(cycleS, depthDb)`, `allowFavouritesAsPulseCues(on)` (off by default) |
| EQ | `setEq(enabled)`, `selectEqPreset(name)`, `setEqBand(index, gainDb)`, `saveCustomEq`, `setPreamp(db)`, `setAutoHeadroom(on)`, `setEqBypass(on)` |
| Feedback | `like(trackId)`, `unlike(trackId)`, `notNow(trackId)`, `blockArtist(artistId)`, `undoFeedback(feedbackId)` |
| Lyrics | `setLyricsOffset(trackId, ms)`, `setLyricsSecondLine(none, romanized, translation)` |
| Session | `setPrivateMode(on)`, `setMixRatio(familiarPercent)`, `setSleepTimer(minutes or end of track)` |

## Error codes

`network`, `offline`, `rate_limited` (with retry-after), `not_found`, `unavailable` (with reason),
`source_down` (browsing or audio), `extractor_outdated`, `forbidden`, `storage_full`, `cancelled`,
`unsupported`, `stale_revision`, `invalid`, `internal`. The UI maps each to its own wording.

## Coming later (leave room in the layout)

Cadence and intervals, queue chaining (proposal), recommendation reasons
and controls, Play on another device and casting, smart playlists, stats, EQ. Their streams and commands
will be added here before their milestone; until then they return `unsupported`.

## Visual reference

The Luma prototype in `docs/design/luma/` (handoff, Luma-Lite.html, screenshots) is the visual and interaction
reference. Its demo data, timers and position-based playlist references are not the data model.

## Delivery order

1. M0/M1 subset first: `playback`, `queue`, `search`, `downloads`, `sources`, `session` and their commands.
2. `FakeAppApi` lands with the first subset, so UI work can start before the engine is finished.
3. Everything else returns `Rejected(unsupported)` until its milestone.
