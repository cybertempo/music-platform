# UI contract

The UI is a separate, swappable package. This file is the only thing it may rely on.
Whoever builds the UI (Codex or anyone else) builds against this contract and nothing else.
The engine side (Rust core, bridge, player backend) implements it.

Status: draft v0.17, 2026-12-30. Changes to this file go through a pull request and bump the version.

**Rule: no feature without a row.** Every user-facing feature has a row in the [Feature map](#feature-map)
naming its milestone, its streams and its commands. Nothing is built, on the UI side or the engine side,
before its row exists. A feature whose milestone hasn't come yet still has its names fixed here; its
streams emit `unsupported` and its commands return `Rejected(unsupported)` until then.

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
- Every command carries a `commandId` and gets `Ack` or `Rejected(reason)`. Queue and playlist edits carry the `expectedRevision`; a stale one is rejected, and the UI shows the new snapshot.
- Position updates are sampled with a timestamp; the UI interpolates between them.
- No stream URLs, tokens or file paths ever reach the UI. Artwork comes as an opaque image handle; local folders and backup files appear only as a display label.
- File and folder pickers, browser sign-ins and system settings pages are opened by the shell when the UI sends the command (for example `addLocalFolder()`), so the UI never handles a path or a token.
- Secrets typed by the user (a server password) are passed once in the command and never come back in any stream.
- Errors arrive as typed codes plus a short message. The UI decides wording and layout.
- Text keeps the original script; a romanized form is supplied separately when known.
- UI-only preferences (skin, layout, bottom-bar order, panel sizes) are stored through `uiPrefs`, so the UI still keeps no state of its own.
- Paged streams (`history`, search results, long playlists) expose `items`, `hasMore` and a `loadMore` command.
- Names below are fixed. A stream marked with a later milestone exists from day one and emits `unsupported` until then.

## Dart representation (settled in v0.5)

- A read is `Read<T>` with `current` and `changes`. Reads are getters on `AppApi` (`api.search`); commands live on
  `api.commands` (`api.commands.search(...)`), so a name can be both.
- A stream whose milestone hasn't come is `Read<AvailabilityResult<T>>`: `Unsupported()` until then, `Supported(value)` after.
- Every command returns `Future<Reply>`: `Ack` or `Rejected(code, message, retryAfter?)`. A command that creates
  something (feedback, playlist, folder, tag, passage, link rule, server, import preview, history import, interval
  schedule, server job, pairing) returns its new ID in `Ack.createdId`, so it can be undone or referenced.
- IDs are opaque strings. Never parse them or build them in the UI.
- Times and durations are integer milliseconds. `sampledAt` is a UTC timestamp on this device's clock; for a
  remote device (M5) the engine converts it to this device's clock before it reaches the UI.
- Artwork is an opaque `ArtworkHandle`. The shell injects the widget builder that draws it; only tests and previews
  resolve fixture handles.
- Output names, EQ preset names and AutoEQ profiles arrive in `outputs`, `eq` and `autoEqResults`. The engine and shell
  discover devices; the UI only shows names and sends IDs.
- `move(entryId, toIndex)`: `toIndex` is the final zero-based index in the queue after the move.
- `remove` on the current entry is allowed: playback moves to the next entry, as `next` would.
- `loadMore(target)`: target is `search`, `history`, `playlist(playlistId)`, `homeShelf(shelfId)` or `exploreShelf(shelfId)`.
- The Offline Library tile uses the reserved playlist ID `offline:library`. It is computed (every verified track), so
  rename, delete and reorder commands on it are rejected with `invalid`.
- Search kinds: `all` (default), `songs`, `videos`, `albums`, `artists`, `playlists`.
- Shelf, search and library items share one shape: `MediaItem = { kind: track | album | playlist | artist,
  id, title, romanizedTitle?, subtitle, artwork?, track? (for kind track) }`.

## Read side (streams with a current value)

### Playback and queue

| Stream | Contents |
| --- | --- |
| `playback` | status (idle, loading, buffering, playing, paused, ended, error), current entry ID, track, position ms + sampled-at time, duration ms, volume (0–100, app volume only), output route name, error code |
| `queue` | revision, entries (entry ID, track, origin: manual, radio, linked, fallback; pinned flag; recommendation reason if any: reason code, short text, source, algorithm version), current index, repeat (off, one, all, count N), shuffle (off, tracks, albums), end behaviour (stop, continue radio, play fallback playlist + its playlist ID), temporary flag (true while "Play temporarily" holds the previous queue), point (the entry the queue stops after or loops up to, if any), linked playlists that play after it, in order (link ID, playlist ID, title, artwork, track count if known), groups (group ID, name if any, entry IDs in queue order) |
| `outputs` | available outputs (ID, name, kind: speaker, headphones, Bluetooth, USB, HDMI, cast receiver), selected output, per-output EQ profile name |
| `playbackModes` | crossfade seconds (0 = off), gapless same-album on/off, loudness normalisation on/off, hold-to-preview available, and per effect (crossfade, Lift, Pulse, EQ, normalisation) whether this backend and output support it, with a reason when not (M4 effects: `unsupported` until M4) |
| `linkedTracks` | rules: rule ID, track A, track B (B always follows A); rejected cycles come back as `invalid` |
| `notices` | short-lived messages with an optional Undo: notice ID, kind (info, undo, warning, error), text code, related IDs, expires-at |

### Discovery and search

| Stream | Contents |
| --- | --- |
| `home` | ordered shelves: shelf ID, kind (`personal`: made for or from the listener, such as `me:mix` "Made for you", `me:recent`, `me:new-from-artists`, `me:similar-artists`, `me:language-…`; `source`: a provider's charts and new releases; planned: daily station, mixes, recent, forgotten favourites, Listen Later, downloads ready, continue listening), title, items (tracks, albums, playlists, artists); per-shelf loading and error |
| `taste` | what the listener said they like, asked at first launch and editable later: status (needed, skipped, done, unavailable), every language on offer (code, name, native name, picked), search text, the artist grid (suggestions or matches: ID, name, picture, picked), picked artists, loading, error |
| `moment` | moment mode, for what the listener wants right now: status (off, starting, on, unavailable), the description it goes by or null, labels for what was understood, loose flag (songs are only close to it), the picked songs it follows when there is no description, example descriptions, preview labels for text being typed, why the last start failed |
| `explore` | shelves from the providers (charts, moods, genres, new releases), by language where the provider supports it |
| `search` | query, kind, groups (recording ID, primary `TrackView`, versions: each with kind original, live, cover, remix or video and its `TrackView`), other results as `MediaItem` (albums, artists, playlists), per-source status, loading flag, has-more |
| `recentSearches` | recent queries (not written in private mode) |
| `importPreview` | link type (song, playlist, both), source, title, artwork, owner, item count, available/unavailable rows with reasons, per row a proposed match + confidence and alternatives, duplicates against the library, suggested local name |

### Detail pages

| Stream | Contents |
| --- | --- |
| `artist(artistId)` | name, romanized name, artwork, top tracks, albums, singles, appears on, related artists, blocked flag |
| `album(albumId)` | title, artists, year (film year separate from reissue), artwork, tracks in order, total duration, offline state |
| `playlist(playlistId)` | revision, title, description, artwork, owner (you, imported from + source), entries (entry ID, track), total duration, offline state, smart flag, folder ID, groups (as in `queue`), editable flag (made here; an online playlist kept in the library isn't) |
| `trackDetails(trackId)` | title, romanized title, artists, singers, composers, lyricists, album, year, language, genre, credits, versions (live, cover, remix, video) with links to each, sources it is available from, chosen version, trim (start ms, end ms), identity correction if any, play count (yours) and provider popularity (kept separate), offline state |

### Library

| Stream | Contents |
| --- | --- |
| `dislikedTracks` | track IDs the listener disliked |
| `bannedSongs` | the songs the listener banned, newest first: track, block ID (for `unblock`), banned at. A song whose details can't be loaded is listed with a stand-in title, so it can still be unbanned |
| `library` | playlists, folders (ID, name, parent, children), Listen Later, tags (ID, name, count), liked songs, local files, server libraries |
| `history` | paged listening log: event ID, track, played at, played ms, manual or automatic, device; not written in private mode or while a moment is on (M1) |
| `localFolders` | folders added by the user: folder ID, display label, track count, last scan, scanning flag + progress, errors (M1) |
| `smartPlaylist(playlistId)` | rules (see Schemas), sort, target duration, refresh schedule, offline pinning, last refreshed, missing-value counts (M2b) |
| `smartPreview` | tracks the draft rules would select, count, total duration, missing values shown (M2b) |
| `stats(period)` | period (week, month, year, all), totals (minutes, plays), top tracks, artists, albums, languages, listening by hour; provider popularity never mixed in (M2b) |

### Downloads, storage and servers

| Stream | Contents |
| --- | --- |
| `downloads` | playlist tiles only: Offline Library first (computed: every verified track), then each downloaded playlist; per tile ready/total ("38 of 40 ready"), missing items with reasons; per track: ready, partial, queued, failed + reason, pin reasons (manual, playlist IDs, automatic); storage used and limit |
| `offlineExtras(trackId)` | per extra saved with the song: artwork, lyrics, metadata and credits, analysis and waveform overview, offline radio features, artist and album info; each ready, missing (with reason) or turned off; storage used per extra. Audio readiness never waits on extras |
| `downloadSettings` | quality (best available, data saver), Wi-Fi only on/off, storage limit, per-extra switches (all on by default) |
| `dataSaver` | available (false: not in this build, show nothing), mode (off, on mobile data, always; off by default), active (data is being saved right now), knows-connection (false: the device can't tell mobile data from Wi-Fi, so don't offer that mode). Lowers streamed audio and covers only; saved songs are always the best quality |
| `storage` | totals by kind (downloads, temporary cache, extras, local index), and per file why it is kept (pins, cache, in queue) |
| `servers` | server profiles: server ID, kind (Navidrome, hub later), display name, address label, signed in (yes/no), reachability (reachable, unreachable, unknown) + last check, writable share for Save to server yes/no (M2a) |
| `serverJobs` | Save to server jobs: job ID (kept through retries), track, server, state (queued, copying, published, indexing, done, failed + reason, waiting for share) (M2a) |

### Imports and history

| Stream | Contents |
| --- | --- |
| `historyImports` | per import: import ID, source (YouTube Music, Spotify, Apple Music, Last.fm), file label, state (reading, matching, review, done, undone, failed + reason), progress, counts (rows, matched, unresolved, duplicates), undoable (M2a: YouTube Music; M3: others) |
| `importReview(importId)` | unresolved or low-confidence rows: row ID, original title/artist as exported, candidates with confidence, chosen candidate or skipped (M2a) |

### Audio modes

| Stream | Contents |
| --- | --- |
| `waveform(trackId)` | overview for the passage editor: duration ms, 1,000 peak values (0–1) evenly spaced over the song; `missing` until analysis has run (M3) |
| `waveformDetail` | the zoomed window last requested: track ID, start ms, end ms, peak values (M3) |
| `passages(trackId)` | saved regions: ID, start ms, end ms, kind (pulse region, favourite), favourite tags (melody, voice, rhythm, feeling), version/time base |
| `pulse` | mode (off, periodic, intelligent), cycle s, depth dB, active cue source (manual region, detected section, steady) (M4) |
| `lift` | enabled, ceiling (your chosen level), baseline reduction dB, ramp s, active region ID, state (steady, rising, holding, releasing) (M4) |
| `cadence` | mode (off, match), target steps per minute and its source (manual, phone sensor), detected spm, half/double tempo choice, current track BPM and match quality (M4) |
| `intervals` | schedules (ID, name, steps: kind work/rest, duration s, target spm or energy), running schedule, current step, remaining s (M4) |
| `eq` | enabled, active profile (a preset, or `Custom` for the listener's own curve), preset names (from the engine; `Custom` is among them once saved), 10 band gains, preamp dB, auto headroom, bypass, the selected output's own profile (empty: it uses the shared curve), applied preamp dB (what the preamp and auto headroom come to), may distort (auto headroom is off and the preamp isn't low enough), unsaved (`Custom` has changes to save), response (what the bands do together, 20 Hz to 20 kHz, to draw). Bands are fixed peaking filters at 31, 62, 125, 250, 500, 1k, 2k, 4k, 8k and 16k Hz, Q about 1.41; gain −12 to +12 dB in 0.5 dB steps; preamp −12 to 0 dB. Separate from `tuning`: both can be on, and the equalizer pauses during a tuning listening test |
| `autoEqResults` | replaced by `tuningChoices` in v0.8; stays `unsupported` |
| `tuning` | the selected output's headphone tuning: noise-cancelling mode (normal, noise cancelling, transparency), enabled, comparing (the original is playing, equally loud), the saved tuning for this mode (estimate or measured, device, target or the listener's own sound, who measured them, difference in dB before and after, bass limited), modes that have one, the running listening test (round, rounds, what to listen for, side playing), whether the last test was applied, whether the listener's own sound is known, whether this output is marked as a speaker |
| `tuningChoices` | search text, matching headphones (name, form, who measured it), guesses for the connected output, headphones worth imitating (name, expected difference before and after, bass limited), loading |
| `hearing` | the hearing check (not a medical test): saved, helping the weaker ear, the running check (step of steps, which ear, which beep of this step, overall progress that grows with every answer, whether the beeps are playing now), the step before it where the listener sets the phone's own volume (and whether that is because it changed during the check), the phone's volume, how the last one ended (changes the sound or not, large difference between the ears, or the problem: volume too loud, too quiet, guessing) |
| `testInterrupted` | a call, an alarm, another app or unplugged headphones stopped the running listening test or hearing check. It keeps its place and rejects answers until the listener goes on: `resume` for the listening test, `replayHearingBeep` for the hearing check |
| `loudness` | estimated listening level: warnings on, limit in dB, level now, share of a week's safe listening used, the warning to show (too loud, week used up). Always an estimate: never call a level safe |
| `lyrics(trackId)` | none, plain text, or synced lines (start ms, text, optional second line for romanization or translation); source label; offset ms |

### Recommendations

| Stream | Contents |
| --- | --- |
| `recommendation` | mix ratio (familiar %, default 69), candidate sources (YouTube Music radio, ListenBrainz, Last.fm, your history, forgotten favourites, sound similarity, passage marks) each on/off, learning paused flag, cooldowns (artist, track), whether the target relaxed because the pool was small (M3; mix ratio works from M1) |
| `blocks` | blocked artists and tracks: block ID, target, created at; blocks affect automatic suggestions only |
| `feedbackLog` | recent feedback with undo: feedback ID, kind, target (recording, artist, passage), aspect, at (M3) |

### Devices and sync (M5)

| Stream | Contents |
| --- | --- |
| `devices` | this device; paired devices (device ID, name, platform, online, last seen, playing what); cast receivers (receiver ID, name, kind: Google Cast, DLNA/UPnP, AirPlay, supported yes/no + reason) |
| `pairing` | state (idle, showing code, waiting, paired, failed + reason), code, expires-at |
| `handoff` | handoff ID, target, state (preparing, ready, committed, failed + reason, rolled back) |
| `remoteTarget` | which device the playback and queue commands currently control (this device or a paired device ID) |
| `sync` | last sync, pending operations, conflicts resolved automatically (count + last few), history sync opted in yes/no |

### App, settings and health

| Stream | Contents |
| --- | --- |
| `sources` | per source: browsing up/down, audio up/down, reason when down (offline, rate limited, `blocked_by_provider`: the provider is asking this network to prove it isn't a bot, extractor outdated, server unreachable), retry-after if known, short status message, and whether saved, local and Navidrome music still play (they do) |
| `session` | private mode on/off and which outside requests still happen, mix ratio (familiar %), sleep timer (remaining, mode, fade-out) |
| `connectivity` | online, offline, or limited (network up but a source unreachable); last change time |
| `settings` | script display (original, original + romanized, romanized), translation language, crash reports (opt-in, off by default), scrobbling summary, Discord status (desktop, later), startup behaviour, language of the app |
| `scrobbling` | services (Last.fm, ListenBrainz): connected, on/off (off by default), pending count; nothing queued in private mode (M2b) |
| `appUpdate` | current version, channel (beta, stable), available version + notes, state (up to date, available, downloading, ready, failed + reason) |
| `helpers` | desktop only: per helper (yt-dlp, Deno): version, update available, state (ok, updating, failed + reason, rolled back to last working) |
| `deviceHealth` | Android: battery optimisation on/off for the app (some phones stop background playback when on), notification permission, local-files permission; desktop: none |
| `features` | switches for experimental or risky features: ID, name, on/off, milestone, description |
| `plugins` | compiled modules: module ID, name, kind (source, recipe, filter), version, declared capabilities, on/off |
| `backups` | last export (time, label), restore state (idle, reading, needs credentials for servers, done, failed + reason) (M2b) |
| `diagnostics` | per device and source: status checks with pass/fail and redacted detail (after core passes) |
| `uiPrefs` | key-value store owned by the UI (skin, layout, bottom-bar order, panel sizes); the engine stores but never reads it |

`TrackView`: track ID, title, romanized title (optional), artists (each: artist ID, name, romanized name optional), album (album ID optional, title), artwork handle, duration ms,
source label, version label, availability (available, offline only, unavailable + reason), offline state,
liked (true/false), in Listen Later (from M2a). A like shows on every open page that lists the song, also when it isn't
in the queue. It counts for every upload of the same recording (YouTube Music lists many songs more than once), and `unlike` works from
any of them; the library lists the song once. A live take, remix or cover is a song of its own. Commands that take a track ID (`playNext`, `addToQueue`, `like`, `dislike`, `addToPlaylist`, `blockTrack`)
work for any song shown, played or not; in an empty queue the first added song waits, paused, for Play.

## Commands

| Area | Commands |
| --- | --- |
| Playback | `play(trackId or entryId)`, `playCollection(kind, id, startIndex, shuffle)`, `pause`, `resume`, `seek(ms)`, `seekBy(ms)` (±10 s buttons), `next`, `previous`, `setVolume(0–100)`, `selectOutput(outputId)`, `playTemporarily(trackIds)` (restores the previous queue afterwards) |
| Queue | `playNext(trackId)`, `addToQueue(trackIds)`, `insertAfter(entryId, trackIds)`, `addCollectionToQueue(album or playlist, id, afterEntryId?)` (no revision; without an entry: after the songs the listener queued), `setQueuePoint(stop after or loop to an entry, stop after or loop a group, or none)`, `remove(entryId)`, `move(entryId, toIndex)`, `moveEntries(entryIds, toIndex)`, `removeEntries(entryIds)`, `undoQueueEdit`, `shuffleEntries(entryIds)`, `groupEntries(entryIds, stop after or loop?)`, `renameGroup(groupId, name)`, `ungroup(groupId, entryIds?)`, `pinEntry(entryId, on)`, `setRepeat(off, one, all, count N)`, `setShuffle(off, tracks, albums)`, `setEndBehaviour(stop, radio, fallback playlistId)`, `clearAutoplay`, `clearQueue` |
| Linked playlists | `linkPlaylist(playlistId)`, `unlinkPlaylist(linkId)`, `moveLinkedPlaylist(linkId, toIndex)` |
| Linked tracks | `linkTracks(trackA, trackB)`, `unlinkTracks(ruleId)` |
| Playback modes | `setCrossfade(seconds)` (M4), `setGapless(on)`, `setNormalisation(on)`, `startHoldPreview(trackId)` / `endHoldPreview` (M4) |
| Search | `search(query, kind)`, `loadMore(target)`, `openLink(text)`, `clearRecentSearches`, `removeRecentSearch(query)` |
| Browse | `loadHome`, `refreshHome`, `loadExplore(section)`, `openArtist(artistId)`, `openAlbum(albumId)`, `openPlaylist(playlistId)`, `openTrackDetails(trackId)` |
| Track | `chooseVersion(trackId, versionTrackId)`, `correctIdentity(trackId, recordingId)`, `setTrim(trackId, startMs?, endMs?)` (M2b), `clearTrim(trackId)` (M2b), `shareLink(trackId)` (returns the public provider page link, never a stream link) |
| Playlists | `createPlaylist(name, folderId?, trackIds?)`, `renamePlaylist(id, name)`, `setPlaylistDescription(id, text)`, `deletePlaylist(id)` (with Undo notice), `addToPlaylist(id, trackIds, expectedRevision)`, `removeFromPlaylist(id, entryIds, expectedRevision)`, `movePlaylistEntry(id, entryId, toIndex, expectedRevision)`, `movePlaylistEntries(id, entryIds, toIndex, expectedRevision)`, `shufflePlaylistEntries(id, entryIds, expectedRevision)`, `groupPlaylistEntries(id, entryIds, expectedRevision)`, `ungroupPlaylistEntries(id, groupId, entryIds?, expectedRevision)`, `renamePlaylistGroup(id, groupId, name, expectedRevision)`, `undoPlaylistEdit(id, expectedRevision)`, `duplicatePlaylist(id)` (an online one becomes an editable copy), `addPlaylistToLibrary(playlistId)` and `removePlaylistFromLibrary(playlistId)` (keep an online playlist; `savePlaylist` downloads) |
| Folders and tags (M2a) | `createFolder(name, parentId?)`, `renameFolder(folderId, name)`, `deleteFolder(folderId)` (playlists move up), `moveToFolder(playlistId or folderId, folderId?)`, `createTag(name)`, `renameTag(tagId, name)`, `deleteTag(tagId)`, `tag(trackIds, tagId)`, `untag(trackIds, tagId)` |
| Listen Later (M2a) | `addToListenLater(trackIds)`, `removeFromListenLater(trackIds)` |
| Smart playlists (M2b) | `previewSmartPlaylist(rules)`, `createSmartPlaylist(name, rules, options)`, `updateSmartPlaylist(id, rules, options)`, `refreshSmartPlaylist(id)` |
| Save | `save(trackId)`, `unsave(trackId)`, `cancelSave(trackId)`, `savePlaylist(playlistId)`, `unsavePlaylist(playlistId)` (keeps other pins), `retryMissing(playlistId)`, `setOfflineExtra(kind, on, applyToExisting)` (all on by default; off can delete saved copies, on can fetch for past downloads), `setDownloadQuality(best, dataSaver)`, `setWifiOnly(on)`, `setDataSaver(off, mobileData, always)`, `setStorageLimit(bytes)`, `clearTemporaryCache` |
| Local files (M1) | `addLocalFolder()` (shell opens the picker), `removeLocalFolder(folderId)`, `rescanLocalFolder(folderId)` |
| Servers (M2a) | `addServer(kind, address)`, `signInServer(serverId, username, password)` (password passed once, stored in the OS keychain), `testServer(serverId)`, `removeServer(serverId)`, `saveToServer(trackIds, serverId)`, `retryServerJob(jobId)`, `cancelServerJob(jobId)` |
| Link import | `previewImport(link, kindHint)`, `chooseImportMatch(previewId, rowId, trackId or skip)`, `addImportToLibrary(previewId, localName)` (saves references only, never downloads), `refreshImport(playlistId)` |
| History import | `startHistoryImport(source)` (shell opens the picker; M2a YouTube Music, M3 others), `chooseHistoryMatch(importId, rowId, trackId or skip)`, `finishHistoryImport(importId)`, `undoHistoryImport(importId)` |
| History | `loadMoreHistory`, `removeHistoryEvent(eventId)`, `clearHistory(range)`, `setHistorySync(on)` (M5) |
| Passages | `loadWaveformDetail(trackId, startMs, endMs, points)` (M3), `savePassage(trackId, startMs, endMs, kind, tags)`, `updatePassage(passageId, startMs, endMs)`, `removePassage(passageId)`, `previewPassage(trackId, startMs, endMs)` (restores position and state after) |
| Pulse (M4) | `setPulseMode(off, periodic, intelligent)`, `setPulsePeriodic(cycleS, depthDb)`, `allowFavouritesAsPulseCues(on)` (off by default) |
| Lift (M4) | `setLift(on)`, `setLiftLevels(baselineReductionDb, rampS)` (ceiling is your chosen volume; system volume never changes) |
| Cadence and intervals (M4) | `setCadence(off or match, spm?, source manual or sensor)`, `setTempoMultiplier(half, normal, double)`, `saveIntervalSchedule(schedule)`, `deleteIntervalSchedule(id)`, `startIntervals(scheduleId)`, `stopIntervals`, `planWorkoutQueue(scheduleId)` |
| EQ | `setEq(enabled)`, `selectEqPreset(name)` (also turns the equalizer on), `setEqBand(index, gainDb)` (also turns it on and starts `Custom` from the current curve), `saveCustomEq` (keeps the current curve as `Custom`), `setPreamp(db)`, `setAutoHeadroom(on)`, `setEqBypass(on)` (the original at the same loudness, for comparing; ends when the curve or output changes), `assignEqToOutput(outputId, profile)` (the selected output gets its own curve, and later changes stay with it; an empty profile returns it to the shared curve), `searchAutoEq` and `applyAutoEq` (replaced by Tuning in v0.8) |
| Tuning | `searchHeadphones(query)` (empty: loads the guesses; send it when the page opens), `loadTuningSuggestions(device?, form)`, `applyTuning(device?, target?, mine)` (`mine`: the listener's own sound), `setTuningEnabled(on)`, `setTuningMode(mode)`, `compareTuning(original)`, `removeTuning`, `startTuningTest`, `playTuningTestSide(a, b)`, `answerTuningTest(a, b, same)`, `undoTuningTestAnswer`, `cancelTuningTest`, `setTuningSpeaker(speaker)` |
| Hearing check | `startHearingCheck` (pauses the music and plays the volume test beep), `answerHearingCheck(heard)` (plays the next; while the volume is set, `true` means it is right), `replayHearingBeep`, `cancelHearingCheck`, `setHearingHelp(on)`, `removeHearingCheck` |
| Loudness | `setLoudnessWarnings(on, limitDb)` (75 to 100), `dismissLoudnessWarning` |
| Taste | `setTasteLanguages(codes)`, `loadTasteArtists`, `searchTasteArtists(query)` (empty: back to the suggestions), `setTasteArtist(artistId, on)`, `finishTasteSetup` (answers when the new home rows are there), `skipTasteSetup`. Every tap is saved at once |
| Moment mode | `startMoment(text)`, `startMomentFromSongs(trackIds)` (empty: the next song played is the first pick), `stopMoment`, `previewMoment(text)`. A rejected start leaves the music and the mode as they were. While it follows picks, `play` and `playCollection` play only the chosen song, then similar ones |
| Feedback | `like(trackId)`, `unlike(trackId)`, `dislike(trackId)`, `undislike(trackId)`, `likeAspect(trackId or passageId, melody, voice, rhythm, feeling)` (M3), `notNow(trackId)`, `blockArtist(artistId)`, `blockTrack(trackId)`, `unblock(blockId)`, `undoFeedback(feedbackId)` |
| Recommendations (M3) | `setRecommendationSource(sourceId, on)`, `pauseLearning(on)`, `resetLearning(scope: session, all)` |
| Lyrics | `setLyricsOffset(trackId, ms)`, `setLyricsSecondLine(none, romanized, translation)` |
| Session | `setPrivateMode(on)`, `setMixRatio(familiarPercent)`, `setSleepTimer(off, minutes N, end of track, after N tracks; fadeOut on/off)` |
| Notices | `undo(noticeId)`, `dismiss(noticeId)` |
| Scrobbling (M2b) | `connectScrobbler(service)` (shell opens the browser sign-in), `disconnectScrobbler(service)`, `setScrobbling(service, on)` |
| Devices (M5) | `startPairing`, `confirmPairing(code)`, `revokeDevice(deviceId)`, `controlDevice(deviceId or this)`, `handoff(deviceId)`, `castTo(receiverId)`, `stopCasting` |
| Settings | `setScriptDisplay(mode)`, `setTranslationLanguage(code)`, `setCrashReports(on)`, `setAppLanguage(code)`, `setFeature(id, on)`, `setPluginEnabled(moduleId, on)`, `setUpdateChannel(beta, stable)`, `checkForUpdate`, `openUpdate`, `updateHelpers` (desktop), `openSystemSetting(batteryOptimisation, notifications, localFiles)` |
| Backup (M2b) | `exportBackup()` (shell opens the save dialog), `restoreBackup()` (shell opens the picker; server passwords are asked again, never copied) |
| Diagnostics | `runDiagnostics`, `exportDiagnostics()` (redacted; shell opens the save dialog) |
| Window (desktop) | `setWindowMode(normal, compact, alwaysOnTop)` |
| UI prefs | `setUiPref(key, value)`, `removeUiPref(key)` |

## Schemas

**Smart playlist rules.** A rule is a group `{ op: and | or, not: bool, items: [rule | condition] }`.
A condition is `{ field, comparator, value }` with fields: artist, singer, composer, genre, language,
year, filmYear, yourPlays, providerPopularity, energy, offlineState, liked, tag, addedAt, lastPlayedAt;
comparators: is, isNot, contains, lessThan, greaterThan, between, inLast (days), isMissing.
Options: sort (field + direction or random), limit (count or target duration ms), max per artist or singer,
refresh (manual, on open, daily), pin offline (on/off).
Fixture: 45 minutes of pre-1990 Malayalam or Tamil, medium energy, at most two songs per singer.

**Interval schedule.** `{ id, name, steps: [{ kind: work | rest, durationS, targetSpm?, energy?: low | medium | high }], repeat: N }`.

**Queue point.** `{ entryId, kind: stopAfter | loopTo | stopAfterGroup | loopGroup }`, one at a time, on the current entry or a later one.
`stopAfter`: the music stops when that entry ends, Play goes on with the next one, and the point is gone. If what
comes next still has to be loaded (a linked playlist, radio, the fallback), Play loads it; `playback` is `loading` meanwhile.
`loopTo`: the queue plays from its first entry to that one, over and over, until the point is cleared or an entry
after it is played. Nothing leaves the queue. The point moves with its entry; if the entry is removed it goes to the
one before. It wins over the end behaviour and over repeat: repeating one song, or each song a number of times, waits
until the point is gone. Next at a `stopAfter` entry plays on; at a `loopTo` entry it starts the loop again.

**Several songs and groups.** What is selected is the UI's own state; it sends entry IDs in the order they were tapped.
`moveEntries` puts them next to each other in that order; `toIndex` counts the queue without them. `groupEntries` puts them
where the first of them that is still to come is, and the current entry leads if it is one of them. A group is always one
unbroken run of two or more songs: what is added or dropped between two of its songs joins it (also `playNext` while it
plays), a song moved away leaves it, one next to its own group's edge stays, and with fewer than two left it is gone. There
are no groups inside groups. Shuffle moves a group as one and keeps its order; a queue point works inside it; suggestions in
it count as the listener's own. `ungroup` puts each song right after the one it used to follow if that is playing or still to
come, or else right before the one that used to follow it if that is still to come, or else leaves it where the group is; the
current entry and played ones don't move. `shuffleEntries`
mixes only those of the songs that are still to come. `undoQueueEdit` takes back the last `move`, `moveEntries`, `remove`,
`removeEntries`, `shuffleEntries`, `groupEntries` or `ungroup` once: order, pins, groups and the point are as before, songs added since stay, and
what plays goes on. Switches: `queue_selection`, `queue_groups`.

**The same in playlists.** A playlist the listener made has `groups` and the same edits with the same rules, only nothing in
it is playing. Undo is for the playlist edited last, until the app closes. Playing, queueing or linking the playlist makes
its groups in the queue; a copy has them too. Online playlists can't be edited, so they have none.

**Points on a group.** `stopAfterGroup` and `loopGroup` follow the group: `entryId` is whichever song is its last, and any of
its songs sets one. `loopGroup` starts once the queue gets to the group and ends when a song after it is played, the point is
cleared or the group is gone. When only one song is left of a group, a loop ends and a stop stays on that song.

**Linked playlists.** They play in order once the songs the listener queued run out, ahead of radio suggestions. Shortly
before its turn a playlist's songs join `entries` (origin `manual`) and it leaves `linkedPlaylists`. One that can't be
loaded, for example offline, stays linked and is tried again; one that is empty or gone is dropped with a notice.
`clearQueue` drops the links too.

**Dislike and Ban.** *Dislike* (`dislike`) means "less like this": the song stays out of the suggestions for a week, after
that it can come up about one day in five, and other songs by its artists come up less often. *Ban* (`blockTrack`, in the
app "Ban", "Unban" and "Banned songs") means never: the app doesn't pick the song by itself anywhere (radio, the fallback
playlist, Home, moments) until `unblock`, and its artists aren't affected. Both also cover other uploads and versions of the
song that the engine recognises by recording code, or by title and artist; banning a remix or live take covers only that
take, and a song the listener likes is never left out for resembling another. Both take the song out of the upcoming
suggestions and the Home picks at once. What the listener plays or queues, their playlists and "Liked songs" aren't
filtered. A like takes back a dislike and the other way round, but not a ban. While a moment is on, a dislike counts only
in that moment, for as long as it lasts: `dislikedTracks` holds the song until the moment ends or another starts, its
artists aren't affected, and a like stays. Likes and bans count for good, also in a moment.

**Moment and the queue.** A moment plays from a queue of its own, with repeat and shuffle off. The first pick, or the
start of a typed moment, sets the listener's queue aside, and songs added while waiting for that pick play after it. When
the moment ends the queue comes back as it was: songs, order, pins, stop or loop point, repeat, shuffle and linked
playlists. The song that is playing finishes first, then the songs the listener added in the moment, each once. Playlists
linked in the moment follow the ones from before.

**Sleep timer.** `{ mode: off | minutes | endOfTrack | afterTracks, value?, fadeOut: bool }`. A timer stops autoplay.

## Error codes

`network`, `offline`, `rate_limited` (with retry-after), `not_found`, `unavailable` (with reason),
`source_down` (browsing or audio), `extractor_outdated`, `forbidden`, `storage_full`, `cancelled`,
`unsupported`, `stale_revision`, `invalid`, `internal`, `needs_sign_in`, `server_unreachable`,
`permission_needed`, `cycle_rejected`, `blocked_by_provider` (YouTube is blocking this network; saved, local and
Navidrome music still play; the app retries later and never hammers the provider), `needs_wifi` (songs are
set to save only on Wi-Fi, and the device is on mobile data). The UI maps each to its own wording.

## Feature map

Every feature in design v2.1, with where it lives here. "Native" means the platform shows it (media
notification, lock screen, Android Auto) and the `ui` package draws nothing.

| Feature | Milestone | Streams | Commands |
| --- | --- | --- | --- |
| Now Playing, mini player, transport | M1 | `playback` | Playback |
| ±10 s, jump to current track | M1 | `playback`, `queue` | `seekBy`; jump is UI-only |
| Volume and output device | M1 | `playback`, `outputs` | `setVolume`, `selectOutput` |
| Queue with priorities, pins, repeat-N | M1 | `queue` | Queue |
| Album shuffle | M1 | `queue` | `setShuffle(albums)` |
| End of queue: stop, radio, fallback playlist | M1 | `queue` | `setEndBehaviour` |
| Queue song menu: add after, stop or loop here | M1 | `queue` (point) | `insertAfter`, `addCollectionToQueue`, `setQueuePoint` |
| Several queue songs at once, undo | M1 | `queue`, `playlist` | `moveEntries`, `removeEntries`, `shuffleEntries`, `undoQueueEdit`, `movePlaylistEntries` |
| Groups in the queue | M1 | `queue` (groups) | `groupEntries`, `ungroup`, `renameGroup`, `setQueuePoint` |
| Groups in playlists | M1 | `playlist`, `library` (groups) | `groupPlaylistEntries`, `ungroupPlaylistEntries`, `renamePlaylistGroup`, `shufflePlaylistEntries`, `undoPlaylistEdit` |
| Linked playlists | M1 | `queue` (linked playlists) | Linked playlists |
| Linked tracks | M1 | `linkedTracks`, `queue` | Linked tracks |
| Gapless same-album, normalisation | M1 | `playbackModes` | `setGapless`, `setNormalisation` |
| Play temporarily | after core | `queue` | `playTemporarily` |
| Undo pop-ups | M1 | `notices` | Notices |
| Home | M1 | `home` | `loadHome`, `refreshHome` |
| Explore (charts, moods, new releases) | M1 | `explore` | `loadExplore` |
| Search (YouTube Music, regular YouTube, versions) | M1 | `search` | Search |
| Recent searches | M1 | `recentSearches` | `clearRecentSearches`, `removeRecentSearch` |
| Pasted links (songs, playlists, direct audio) | M1 | `importPreview` | `openLink`, Link import |
| Artist, album, playlist pages | M1 | `artist`, `album`, `playlist` | Browse, `playCollection` |
| Track details, credits, versions, share | M1 | `trackDetails` | Track |
| Identity correction | M1 | `trackDetails` | `correctIdentity` |
| Playlists: create, edit, reorder, delete | M1 | `library`, `playlist` | Playlists |
| Online playlists in the library | M1 | `library` | `addPlaylistToLibrary`, `removePlaylistFromLibrary` |
| Likes | M1 | `TrackView.liked` | `like`, `unlike` |
| Dislikes | M1 | `dislikedTracks` | `dislike`, `undislike` |
| Save and downloads (playlist tiles, Offline Library) | M1 | `downloads` | Save |
| Everything about a song saved with it | M1 | `offlineExtras`, `downloadSettings` | `setOfflineExtra` |
| Data saver | M1 | `dataSaver` | `setDataSaver` |
| Download quality, Wi-Fi only, storage limit | M1 | `downloadSettings`, `storage` | Save |
| Storage view (why each file is kept) | after core | `storage` | `clearTemporaryCache` |
| Local folders | M1 | `localFolders`, `library` | Local files |
| Listening log | M1 | `history` | History |
| Private mode | M1 | `session` | `setPrivateMode` |
| Mix slider (69% familiar default) | M1 | `session`, `recommendation` | `setMixRatio` |
| Sleep timer (minutes, end of track, after N, fade) | M1 | `session` | `setSleepTimer` |
| Lyrics, synced, offset | M1 | `lyrics` | Lyrics |
| Script display and romanization | M1 | `settings`, `TrackView` | `setScriptDisplay` |
| EQ (10 band, presets, per output) | M1 | `eq`, `outputs` | EQ |
| Source status, offline and limited states | M1 | `sources`, `connectivity` | none |
| App updates, beta and stable channels | M1 | `appUpdate` | `checkForUpdate`, `openUpdate`, `setUpdateChannel` |
| Desktop helper updates (yt-dlp, Deno) | M1 | `helpers` | `updateHelpers` |
| Battery optimisation and permissions (Android) | M1 | `deviceHealth` | `openSystemSetting` |
| Crash reports (opt-in) | M1 | `settings` | `setCrashReports` |
| Feature switches, plugins on/off | M1 | `features`, `plugins` | `setFeature`, `setPluginEnabled` |
| Compact and always-on-top player (desktop) | M1 | none | `setWindowMode` |
| Skins, layout, panel sizes | M1 | `uiPrefs` | UI prefs |
| Media notification, lock screen, headset buttons | M1 | Native | Native |
| YouTube Music history import (Takeout) | M2a | `historyImports`, `importReview` | History import |
| Spotify playlist import | M2a | `importPreview` | Link import |
| Navidrome server profiles | M2a | `servers`, `library` | Servers |
| Save to server | M2a | `serverJobs` | `saveToServer`, `retryServerJob`, `cancelServerJob` |
| Listen Later, tags, folders, folder view | M2a | `library` | Folders and tags, Listen Later |
| Android Auto | M2b | Native | Native |
| Smart playlists | M2b | `smartPlaylist`, `smartPreview` | Smart playlists |
| Two-line lyrics | M2b | `lyrics` | `setLyricsSecondLine` |
| Trims | M2b | `trackDetails` | `setTrim`, `clearTrim` |
| Headphone tuning ("sound like…", suggestions, listening test, per output) | M2b | `tuning`, `tuningChoices`, `outputs` | Tuning |
| Hearing check | M2b | `hearing` | Hearing check |
| Loud-volume warning | M2b | `loudness` | Loudness |
| Scrobbling (off by default) | M2b | `scrobbling` | Scrobbling |
| Stats | M2b | `stats` | none |
| Backup, export and restore | M2b | `backups` | Backup |
| First-launch setup (languages, artists) and picks on home | M2b | `taste`, `home` | Taste, `setMixRatio` |
| Moment mode (typed or from picked songs) | M3 | `moment`, `home` (`me:moment` in place of `me:mix`), `queue` (reason `moment`) | Moment mode |
| Recommender reasons and controls | M3 | `queue` (reasons), `recommendation`, `feedbackLog` | Recommendations, Feedback |
| Blocks (automatic suggestions only) | M3 | `blocks`, `bannedSongs` (M1) | `blockArtist`, `blockTrack`, `unblock` |
| Passage marks (pulse regions, favourites) | M3 | `passages`, `waveform`, `waveformDetail` | Passages |
| Other history importers (Spotify, Apple, Last.fm) | M3 | `historyImports` | `startHistoryImport` |
| Crossfade | M4 | `playbackModes` | `setCrossfade` |
| Hold-to-preview | M4 | `playbackModes` | `startHoldPreview`, `endHoldPreview` |
| Manual Lift | M4 (Lift as core: pending your decision) | `lift`, `passages` | Lift |
| Pulse (periodic, intelligent) | M4 | `pulse` | Pulse |
| Cadence matching | M4 | `cadence` | Cadence and intervals |
| Intervals and workout queue | M4 | `intervals` | Cadence and intervals |
| Remote control of another device | M5 | `devices`, `remoteTarget` | `controlDevice` |
| Pairing | M5 | `pairing`, `devices` | `startPairing`, `confirmPairing`, `revokeDevice` |
| Handoff | M5 | `handoff` | `handoff` |
| Casting to known receivers | M5 | `devices`, `outputs` | `castTo`, `stopCasting` |
| Sync status and history sync | M5 | `sync` | `setHistorySync` |
| Diagnostics with redacted export | after core | `diagnostics` | Diagnostics |
| Discord status (desktop) | later | `settings` | added with its row update |
| Customizable bottom bar | later | `uiPrefs` | UI prefs (UI-only) |
| Synchronized rooms, optional hub | later | reserved: `rooms`, `servers` kind hub | added before its milestone |
| Research: melody similarity, raga hints, journeys | research | none yet | added only after a test shows a benefit |

## Visual reference

The Luma prototype in `docs/design/luma/` (handoff, Luma-Lite.html, screenshots) is the visual and interaction
reference. Its demo data, timers and position-based playlist references are not the data model.

## Delivery order

1. M1 subset first: `playback`, `queue`, `search`, `home`, `artist`, `album`, `playlist`, `library`, `downloads`,
   `offlineExtras`, `sources`, `session`, `notices` and their commands.
2. `FakeAppApi` lands with the first subset, so UI work can start before the engine is finished. It implements
   every stream above; later-milestone streams emit `unsupported` so the UI can show their "coming later" state.
3. Everything else returns `Rejected(unsupported)` until its milestone.

## Changing this contract

A new feature, or a change to one, adds or edits its Feature map row and its streams and commands in the same
pull request, and bumps the version. The UI side lists anything it needs but can't find under "Contract
proposals" in its pull request description instead of inventing a field.
