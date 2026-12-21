# Luma | Complete product, UI and engineering handoff

**Prepared for Claude · 21 December 2026 · Working name only**

## 1. Read this first

This is the consolidated brief for the music app. The current Music platform design v2.1 export is reproduced in the appendix, including its M0 evidence table and review amendments. Sections 1–10 below capture the later conversations, working prototype, missing production behavior and acceptance examples. The Markdown file is self-contained. The optional package adds the interactive reference and ten screenshots.

**Direction for Claude.** Continue from the existing repository and its tests. Preserve the Rust engine and Flutter shell, swappable UI and milestone order. Apply the later user requirements below where they change the earlier plan. Treat suggestions as proposals. Recheck actual repository status before acting on the dated evidence. Keep unrelated user work intact. Do not infer authorization to publish, invite testers, buy certificates, change the server or merge a pull request from this handoff.

**Product goal.** A fast, free, personal music platform that works on Android, macOS and Windows. Users should be able to find music online without setting up a server, bring existing collections into one library, keep songs available offline, move playback between devices and personalize how a session sounds. The optional home server adds capabilities. A listener should still be able to enjoy local music with no network.

### What changed since v2.1

| Topic | Current direction |
|---|---|
| Downloads | Playlist tiles only. Offline Library comes first. Other downloaded playlists are peers. |
| Imports | A share link opens a preview. Add to Library saves references. Download is a separate, explicit action. |
| Workout Pulse | Two user-facing modes, Periodic and Intelligent. Manual regions override automatic highlights. |
| Marking | Use one adjustable editor with a moving playhead and independent start and end handles. The old fixed 18-second control is superseded. |
| Equalizer | Live 10-band EQ, presets, a saved custom curve, preamp, auto headroom and bypass. |
| Queues | Keep linked tracks and explicit end behavior. Multi-queue chaining is a proposed extension. |
| UI evidence | A working browser prototype and screenshots now exist. Flutter implementation and native device verification remain separate tasks. |

### Reference package

Open Luma-Lite.html locally for the small, self-contained prototype. Luma.html embeds the artwork for a faster start. They expose the same flows. The supplied images show isolated sample data. The HTML uses generated music, fictional names, handcrafted artwork, Manrope and Lucide icons. Preserve applicable notices. Do not carry sample data or browser-only assumptions into the native product.

## 2. Interface and interaction design

**Visual baseline.** Use a charcoal canvas (#101112), panel surfaces (#161719), near-white text (#F6F6F4), secondary gray (#A1A3A9) and lime (#D3F785) for selected states and primary actions. Use Manrope with native-script fallbacks. Keep titles prominent, the hierarchy quiet and the artwork vivid. Reference sizes are 14 px body, 12 px secondary, 22 px section titles, 9–13 px artwork radii and 22 px featured panels. Centralize these as scalable Flutter tokens. Support light, dark, OLED and reduced-motion preferences as planned.

**Desktop.** A persistent left rail groups navigation, collection and playlists. The center holds search, daily station, mixes and recent songs. The right panel switches between Queue and Lyrics and can collapse. A fixed player carries artwork, transport, seek, volume, EQ, output and expand controls. Preserve media keys, keyboard focus, Cmd/Ctrl+K search, Space transport and arrow seeking outside text fields and sliders. Support compact and always-on-top layouts, resizable panels and high-DPI displays.

**Phone and tablet.** The prototype uses Home, Explore, Library, Downloads and Queue tabs, a top search/paste field and a persistent mini player. Expand the current track into Now Playing. Include artwork, original script and romanization, live progress, transport, lyrics, passage marking, EQ, pulse, timer and output selection. Tablet and narrow desktop layouts should adapt to available space. The HTML uses breakpoints near 760 and 1080 px. These are references, not required device classes.

**Production polish.** On the 390 px reference screen the pulse entry can fall below the first fold. Keep it discoverable by reducing artwork height when needed, avoiding bottom-bar overlap and ensuring scroll access with large text. Use comfortably sized touch targets, visible focus, semantic labels, contrast checks and keyboard alternatives. Test Malayalam, Tamil, Hindi and mixed Latin scripts, long song names, RTL layouts and missing artwork.

### Motion and feedback

- Toggle squash should compress during contact and settle into the new state on release. Show the actual state to assistive technology.
- Hold to confirm destructive actions for about one second. Let a user cancel by leaving the control or releasing early. Offer an accessible confirm alternative and Undo where possible.
- Skeleton handoff should preserve the final artwork and text geometry. Show it only for real waits. Never delay a fast result to show an animation.
- Button-to-progress changes Download into a progress ring and then a verified check. Support cancel, retry, storage-full and partial states in the same location.
- Velocity tilt on cover hover and queue drag should be subtle and return to neutral. Supply Move up/down as alternatives. Preserve scroll and cancel cleanly.
- Use brief spring feedback for likes and presses, a connected mini-to-full-player transition, smooth sheet dismissal and visible undo notices. Disable unnecessary motion when requested. Prefer modest transitions around 180–350 ms. Keep animation work away from the audio thread.

**Implementation boundary.** Follow the v2.1 Flutter package, token, component and slot model. Expose typed state and commands for link previews, pin changes, passage spans, pulse preferences and EQ. The Rust session validates changes. No widget should call an extractor, database or audio filter directly.

## 3. Import from link and library behavior

### Required flow

1. Enter through Library → Import from link, or paste into Search and choose Preview import. Support clear song and playlist choices plus automatic detection. If a link identifies both a video and a playlist, let the listener choose.
2. Show the source, type, title, artwork, owner when available, item count, availability and duplicates. Let the user rename the local copy. Explain what a private, removed, expired or unsupported link needs.
3. The primary action is **Add to Library**. No audio download, offline pin or server copy happens automatically. Fetch only the metadata needed for the preview. Do not count an import as a play, like or recommendation signal.
4. Keep original order, intentional repeated entries, source IDs, match confidence and unavailable rows. Normalize share variants and tracking parameters without discarding meaningful IDs. Avoid persisting private access credentials. Reimporting the same link should show the existing collection and an optional refresh preview.
5. Save the imported playlist as a first-class library playlist. Include it in search, folder organization and queue actions. Songs can be played from an exact available source or opened at the provider. Never silently replace a studio recording with a live, cover or remix version.
6. Offer separate Download song, Download playlist, Download available songs and Save to home server actions as supported. Use explicit destination and quality preferences. The full import must remain browsable even when only part can be saved.

**Important edge case.** Adding a new import to an already pinned or auto-refreshing collection can indirectly start a download. Explain any existing automatic policy before applying it. Default standalone imports remain unpinned.

### Provider reality

- YouTube Music and regular YouTube remain the intended primary discovery paths. Keep browsing and playback resolution isolated. The baseline proposes rustypipe for catalog work, yt-dlp and Deno on desktops, and bundled NewPipeExtractor on Android. Actual capabilities depend on the item, provider permissions and successful integration.
- Support public share links from Spotify, Apple Music, SoundCloud and other supported providers. Keep Spotify playlist transfer separate from listening-history import. No direct Spotify audio export is established. The original source link remains available.
- Distinguish a saved bookmark from a resolved collection. The prototype recognizes share URLs and stores links. It cannot enumerate arbitrary commercial playlists or access a user's private account. It can append individual links and read compatible public M3U manifests. Native provider integration remains outstanding.
- Direct audio links can stream or be saved in the prototype when the browser and host permit it. Browser storage is device-specific. Linked audio currently uses a separate HTML player. Production should route all eligible audio through the shared queue, EQ and pulse pipeline.

## 4. Downloads and storage

**The Downloads root contains only playlists.** No loose rows of songs, extra category folders or duplicate all-tracks sections. Always show Offline Library, including at zero songs. Put all downloaded playlists at the same level. Open a tile to see its tracks.

```
Downloads
  Offline Library     12 songs
  Slow mornings        4 songs
  Night drives         4 songs
  Rainy days           4 songs
```

The example shows counts from a demo state. Real counts come from verified local assets. Offline Library is a computed collection. A track saved directly appears there even without a playlist. A playlist saved for offline use contributes all its locally verified recordings. Keep distinct actual versions separate and show one entry for duplicate references to the same recording.

- Represent pin reasons separately for manual saves, playlists and automated retention. Store one compatible asset and reference it from all owners. Removing a playlist pin must preserve the playlist in Library, all other pins and separately downloaded songs.
- Show progress or partial status on the playlist tile, such as 38 of 40 ready. Expose missing titles and reasons inside. Temporary cache alone never means downloaded. A server-only copy is not ready on a phone.
- For an offline-enabled playlist, reconcile only changed tracks. A user can keep an individual track independently. Explain which pins retain it. Never erase a user's original local music when removing a download.
- Provide pause, resume, bounded retry, storage limits, Wi-Fi and charging options, data-conscious quality, cache eviction, and exportable folders or M3U8 where appropriate. Keep transient data lower priority than manual pins. Store library identity independently of file paths.
- Save to the home server uses one idempotent job, an approved writable share, staged verification and confirmed Navidrome indexing. A missing server leaves a pending job. It must not block local playback.

## 5. Workout Pulse and precise passage selection

### Both entry points use one editor

Open Now Playing → Mark pulse region, Now Playing → Mark part, or Workout Pulse → Mark pulse region. Mark part also exposes favorite-passage feedback. Never force a fixed 18-second selection. The initial five seconds are a convenience. No region is saved until the listener confirms it.

- Display the entire song, current elapsed time, total duration and selected span. The white playhead moves during playback. Two distinct lime handles delimit the highlighted region. Preserve the full-song overview when the detail waveform is zoomed.
- The overview relocates the selection while retaining duration. Tapping the detailed waveform seeks without changing the selection. Keep the playhead visible on the overview when outside the zoomed window.
- Drag either boundary independently. Offer 5, 10 and 30 second shortcuts, zoom, start and end readouts, ±1-second buttons, Use playhead on each boundary and keyboard or screen-reader adjustments. Support any valid whole-second duration from one second to the track length. Clamp at the end and prevent crossing, including tracks shorter than a preset.
- Show live selection duration. Preview includes a lead-in and fade-out when room permits. Preserve original position, play/pause state, mode and level on cancellation. Seeking, timer expiry, interruptions and track changes must not apply a draft to another song.
- Save multiple regions per recording and version. List the times and allow editing or removing one. Preserve them across restarts and synchronize manual spans as permitted by the user. When highlights overlap, use the maximum requested envelope rather than summing boosts.
- Provide **Save pulse region** and **Save favorite only** as separate intents. Favorite tags include Melody, Voice, Rhythm and Feeling. The prototype currently considers favorites as fallback pulse cues. For production, respect “favorite only” by requiring explicit opt-in before using favorites for intensity. Do not change the underlying composition or instrumentation when marking a region.

### Mode behavior

**Periodic.** Use smooth repeating rises and falls, with adjustable cycle and depth. Prototype range is 5–90 seconds, starting at 20 seconds. Depth is 1–6 dB, starting at 3 dB. A periodic pulse needs no section analysis.

**Intelligent.** Use manual pulse regions first. Otherwise consider confident musical section detection from song structure, beats, repeated motifs and other available evidence. A popular replay, favorite passage or loud moment is not automatically a good workout climax. Stay steady under low confidence and show the active cue source. The demo has predefined chorus timings, not learned detection.

**Gain contract.** The user’s chosen reference is the maximum. Lower the baseline between peaks and rise toward the reference. Never turn up the system volume. The prototype uses five-second transitions. Keep the v2.1 six-second ramp as a separate configurable test case. Example — mark 2:14–2:48, start at 2:08, reach the ceiling at 2:14, ease back after 2:48. A five-second selection means five seconds at the highlighted level, with the approach and release outside it where possible.

**Other running features.** Keep cadence matching with half/double tempo, manual input, interval schedules and workout-aware queue planning. Test 164 steps per minute against 82 BPM. Never make running mode dependent on raga analysis or a server.
## 6. Equalizer and playback engineering

**Access.** Now Playing → Equalizer, Settings → Equalizer and the desktop transport shortcut. Show the active profile or Off at the entry point. Let users compare bypass and processing during playback.

**Working browser reference.** Ten live peaking filters, ±12 dB per band, 1 dB steps, Q about 1.41, frequency response display, one saved custom curve, reset, input trim from −12 to 0 dB, auto headroom and persisted settings. Values below are prototype starting points in ascending frequency order. They are not headphone calibrations.

```
Band (Hz)    31  62 125 250 500  1k  2k  4k  8k 16k
Flat          0   0   0   0   0   0   0   0   0   0
Bass boost    5   6   5   2   0  -1   0   0   1   1
Vocals       -3  -2  -2  -1   1   3   4   2   0  -1
Acoustic      1   2   1  -1   0   2   2   1   3   1
Warm          2   3   3   2   1   0  -1  -2  -3  -4
Workout       4   5   3   0  -2   0   2   3   3   2
Late night   -4  -3   0   1   2   2   1   0  -2  -4
```

**Production signal path.** Decode → normalization → headroom and EQ → track gain envelope → transition mixer → output peak management → active route. Evaluate actual combined gain, including overlapping filters and crossfades. A response-curve estimate cannot guarantee peak protection. Smooth parameter changes, route changes and bypass. Provide visible reasons for unsupported effects. No UI work or blocking network, disk or model calls on the audio callback.

Retain AutoEQ subject to dataset licensing, route-specific EQ, gapless playback and per-output settings. Advanced proposals include named custom presets, parametric editing and automatic profile selection per headset. These are separate from the prototype’s single custom curve. Do not apply EQ twice when the platform or cast target processes audio.

## 7. Queue behavior and music intelligence

**Queue model.** Give every occurrence a stable entry ID, even for duplicate recordings. Protect manual entries, Play Next, pins and committed transitions. Keep drag reorder, keyboard movement, removal with undo, repeat, repeat N, reversible shuffle, shuffle by album, clear and save as playlist. Named queues and snapshots are useful extensions. Sleep timers can stop after a duration, track count or song end with a smooth fade where supported.

- **Linked tracks are part of the plan.** A normally leads into B even in radio and shuffle. If the listener explicitly queues C next, play C first and keep B pending. Reject cycles. State what happens when B is missing.
- **End behavior is part of the plan.** Choose Stop, Continue radio or Play fallback playlist. Prevent automatic radio from starving the fallback. A sleep timer overrides continuation. Preserve previous queue state for the later Play temporarily action.
- **Queue chaining is a proposal.** A morning queue could lead into workout, recovery and radio. A future chain could carry per-stage time limits, shuffle, crossfade, EQ and pulse overrides. Require cycle detection and restore the listener’s normal settings when it ends. This is not implemented in the browser.

**Adaptive radio.** Keep the adjustable 69% familiar / 31% discovery target. Decay short-lived intent separately from lasting taste. A like gently steers later suggestions. Marking the melody is stronger evidence for melodic similarity. Not now affects this session. Never this artist is explicit. Ignore interruptions, errors and handoffs as negative signals. Cool down repeatedly recommended songs and distinguish intentional replay from automatic repetition. Preserve Freeze, Undo, Reset, explanations and private sessions.

**Research direction.** Find music similar to a specific refrain, instrumental or other passage. For older Indian film music, model Hindustani and Carnatic influences separately, including multiple influences over time. Keep confidence, provenance, native names, aliases and human corrections. Allow abstention. Use melodic movement relative to tonic, phrasing, ornamentation and resting notes rather than inferring raga from a scale alone. Test across languages, singers, composers, films and decades. A Malayalam refrain should be useful even without a raga label.

Separate shared song analysis from personal events and corrections. Key layers by asset fingerprint, time base, analyzer and version. Re-align a passage before applying it to a music video with an intro. Generate expensive layers in the background or on the optional server. Compare plain radio, melody similarity and reviewed raga hints in blind sessions. Measure saves, skips, intentional replays, variety and satisfaction. Earlier synthetic-listener experiments are hypotheses only. Keep diagnostics and analytics local by default. No compulsory LLM.

## 8. What the prototype proves and what remains

| Area | Current HTML | Native production work |
|---|---|---|
| Playback | Short Web Audio demo patterns and a separate audio element for direct links | Real codecs, background service, native controls, queue and shared DSP |
| Import | Link parsing, preview, saved references, manual track links and supported M3U | Real platform resolution, matching, refresh and account permissions |
| Downloads | Demo pins and limited compatible browser audio storage | Durable resumable cache, portable storage, verified assets and server jobs |
| Pulse | Configurable envelope, real manual spans, demo section timing | Full track analysis, interruptions, device integration and persistent route settings |
| EQ | Live filters on synthesized music, working bypass and saved curve | Native audio integration, supported sources, calibration and physical-device validation |
| Radio and lyrics | Small rule-based demo, example text, illustrative timing | Real recommendation learning, actual lyrics and reliable timing |
| Devices | Picker and pairing preview | Actual pairing, transfer, device control, casting and synchronization |
| Privacy | Partial suppression of demo activity | Full private boundary from the appendix, recovery and deletion tests |
| Visual craft | Interactive responsive layouts and representative animations | Flutter components, native gestures, accessibility, profiling and goldens |

**Known demo limits.** Generated illustrations, waveform bars and chorus hints are illustrative. The demo data is local to a browser profile and may differ by file. Loading indicators and demo pin progress simulate operations. The prototype is not the production data model. Do not port its position-based playlist references, demo timer behavior, mock account, hardcoded catalog or simulated transfer states as backend logic.

**Evidence update.** The baseline says UI prototypes had not started. That is historical. Browser work now includes desktop and phone-size Chrome checks for playback, search, queue controls, import deduplication, sample M3U and audio responses, playlist pin retention, adjustable five- and ten-second marks, pulse controls, EQ filters, bypass and custom recall. Screenshots were refreshed for this handoff. No successful native app test is implied. Live commercial playlist access, native accessibility, device battery, real music analysis, LAN pairing and multi-platform audio remain unverified by this handoff.

## 9. Acceptance checklist for Claude

- **M0.** Reconcile the dated evidence table with the repository. Confirm current branch, CI and build artifacts. Keep compile, decode and audible playback as different results. Use real AAC and Opus on Android, Mac and Windows. Test the shared proxy, competing reads, memory, timing, route switching, audio focus, gapless and locked-phone behavior. Compare backend capability and cost. Use a controlled fixture before testing a live provider.
- **M1.** From a fresh installation, open Search, play, explicitly download an eligible track, restart offline and play it through. Validate playback and queue survival on each target. Implement the import preview and the playlist-only Downloads structure early. Verify the private-mode boundary after a crash and reconnect. Check optional helper size separately from the core app.
- **M2a.** Import a track and playlist twice through variant links. Check deduplication, repeated entries, unavailability, no automatic audio download and undo. Exercise Spotify playlist import separately from history. Test Navidrome and Save to server. Save two overlapping playlists and a standalone song. Remove one playlist download and verify the two remaining pin sources.
- **M2b.** Ship library extras, Android Auto, smart playlist fixture, two-line lyrics, timers and EQ. Apply Bass boost, adjust one band, save, bypass, restore, switch output and verify no unexpected level jumps. Test offline status and backup restore on a second OS.
- **M3.** Deliver passage marking with independent boundaries. Test a 5-second passage and a 10-second passage inside the same recording. Confirm favorite-only behavior and that undoing radio feedback preserves later manual edits. Evaluate real listening separately.
- **M4.** Exercise Periodic with no analysis, Intelligent with manual spans and steady fallback. Test a 5-second highlight, adjacent and overlapping spans, the first and last seconds, preview cancellation, seek, output switch, EQ, timer and crossfade together. No automatic system-volume changes.
- **M5.** Prove control and all six directed handoffs, lost acknowledgements, stale commands, unpaired rejection, duplicate listen prevention and convergence of offline edits. Keep device volume, EQ, credentials, local paths and pins device-local. Sync eligible manual marks with versioned time bases.
- **Before beta.** Verify corresponding source and dependency packaging, update signing and recovery on all supported platforms, data migrations and crash report privacy. Confirm beta access and fees with the owner. Keep the friends beta separate from the personal build.

## 10. First response requested from Claude

Read this brief and inspect the actual worktree before changing implementation. Summarize existing work, report any hard blocker, then identify the next unverified M0 item. Use the sample screens and HTML as visual references when available. Return a short change list, tests actually run, evidence by device and remaining gaps. Do not repeat the full design review unless new evidence changes a decision.

**Boundaries and corrections.** The original decision and release tables below preserve the supplied wording. Treat software license, signing, pricing and distribution assertions as items to recheck against actual dependencies and channels before shipping. The M1 phrase “leaves no trace” refers to the specific private-mode test later in the appendix. A matching first chunk and length are preliminary checks only. Require trustworthy asset-version continuity or restart the partial transfer. A claimed provider capability is not a guarantee of permissions or reachability. Owner choices already parked stay parked.

## Screen index

The companion package uses these filenames. Each screenshot is a design reference, not a device certification.

1. 01-desktop.png — Home, expanded queue and transport.
2. 02-home.png — phone Home with mini player.
3. 03-playing.png — Now Playing, EQ and pulse access.
4. 04-editor.png — ten-second selection, adjustable handles and playhead.
5. 05-pulse.png — Intelligent mode and a saved highlight.
6. 06-eq.png — live EQ profile and headroom.
7. 07-library.png — collection and import entry.
8. 08-import.png — link and type selection.
9. 09-downloads.png — playlist-only Downloads with sample pins.
10. 10-queue.png — protected entries and radio.


---

# Appendix A · Supplied v2.1 design and historical evidence

# Music platform design v2.1

Dec 21, 2026 · @Someone

This is the authoritative design. It replaces v2 where they differ, folds in Codex’s final review, and keeps your parked decisions open. Nothing here implies inviting friends, publishing builds, changing the home server or buying signing services.

## Decisions

Status: **Decided** means you chose it. **Recommended** means it’s the plan unless you say otherwise. **Proposed** waits for your go-ahead. **Parked** is open on purpose.

| Area | Decision | Status |
| --- | --- | --- |
| Stack | Rust core (session, queue, library, cache, recommender) + Flutter UI via flutter\_rust\_bridge 2.13, SQLite with FTS5 | Decided |
| Data model | Compositions, recordings, release tracks, source references, audio assets and queue entries are separate; every queue entry has its own ID. Original film year is kept apart from reissue year. A cover, live performance or different edit is never merged silently | Recommended |
| YouTube browsing | rustypipe for search, browse, lyrics and radio | Decided |
| YouTube audio | yt-dlp + Deno worker on desktop; NewPipeExtractor on Android; no YouTube sign-in in v1 | Decided |
| Player | media\_kit is the baseline; M0 compares mpv\_audio\_kit on the same test files and picks the cheapest that passes, per platform. A custom audio engine needs a written blocker and cost comparison | Recommended |
| Plugins | UI is a separate swappable package (tokens, components, slot-based blocks, layouts). Compiled Rust modules (each with a module ID, host API version, declared capabilities and an on/off switch) + schema-checked recipe files; invalid recipes are isolated; native features need an app rebuild; no runtime script engine for now; only the session changes the queue | Recommended |
| Platforms | Android, macOS and Windows apps build and play from day one. Android and Mac may lead secondary features by one milestone; core parity at release | Recommended |
| Linux | Best-effort builds. iOS is out of scope (no YouTube extractor path, no free sideloading) | Proposed |
| Sync | Versioned records + append-only events with defined merge rules; Automerge only if conflict tests show a need | Recommended |
| Navidrome | Your own music via Navidrome over the tunnel; HTTPS is the acceptance target | Decided (Navidrome), Recommended (HTTPS) |
| Plain HTTP inside the tunnel until HTTPS is live | Only as an explicit choice by you | Parked |
| Recommender | No LLM; 69% familiar / 31% new by default, adjustable | Decided |
| First history importer | YouTube Music (Google Takeout) | Decided |
| Lift and Pulse | Manual Lift, Pulse, ramps and ceilings as M4 core; automatic section detection experimental | Recommended, pending you |
| Research | Melody similarity, raga hints, journeys run separately and never block a milestone | Recommended |
| Licence | GPL-3.0 (rustypipe and NewPipeExtractor require it). Anyone may use or pass the app on; each release attaches its source and licence notices automatically. Exact dependency licences are checked against shipped binaries before any beta. GPL rules out Apple’s App Store later; sideloading and GitHub releases are fine | Decided |
| Sharing | About 10 friends in a later beta | Proposed |
| Friends’ access and updates | See Quality, releases and the friends beta | Proposed |
| App name, speakers or TVs, paid signing (phone settled: OnePlus 15R, Android 16) | Open | Parked |

## Delivery plan

M0 starts now. Each milestone ends with core playback working on Android, macOS and Windows. Listening-quality results are reported separately from functional pass criteria.

| Milestone | Ships | Evidence so far | Experiments left | Pass criteria |
| --- | --- | --- | --- | --- |
| M0 Proofs | Installable builds on all three platforms, backend choice, baselines, UI prototypes | Bridge round trip, media\_kit EQ and live filter changes on Linux; yt-dlp and NewPipe (desktop JVM) streams on Mac; 1 MiB range fetches at full speed; Rust core and CI | Everything in the M0 checklist below | Real AAC and Opus playback works on all three platforms, a backend is chosen with its missing effects listed, and Search to Play to Save to offline replay works through the proxy. Other items have a status and next action |
| M1 Daily playback | YouTube Music and regular YouTube search and playback, pasted direct audio links, shared cache, Save, local files, queue rules, listening log with private mode. Desktop helpers update manually or simply; the full signed atomic updater comes before the friends beta | Phase 1 queue and engine code with tests | Real-device time to first sound | A local file plays on every platform. Fresh install: find a track online, save it, restart offline, play it through. The queue survives a restart. Private mode leaves no trace |
| M2a Library basics | YouTube Music history import, Spotify playlist import, Navidrome streaming and original downloads, Save to home server, Listen Later, tags, folders | Takeout format known (no play length) | Navidrome over the tunnel from each device | Importing twice changes nothing and undo works. Server unreachable, interrupted and reconnected states behave as specified |
| M2b Library extras | Android Auto (moved from M2a; tested on the Desktop Head Unit), smart playlists, two-line lyrics, trims, EQ with AutoEQ, timers, scrobbling (off by default), stats | None | AutoEQ data licence check | Smart playlists refresh correctly. Export and restore work across platforms |
| M3 Discovery | Recommender with slider, reasons and controls; passage marks; other importers | None | Listening experiment against plain radio | Feedback, undo, artist blocks, protected queue entries, cooldowns and fallback to plain radio all pass deterministic tests. Listening results reported, inconclusive allowed |
| M4 Audio modes | Crossfade where supported, hold-to-preview, manual Lift, Pulse, Cadence, intervals | Depends on M0 audio results | Two-player behaviour on phones | No clicks or gain jumps on speaker, headphones and Bluetooth. Unsupported effects are visibly disabled |
| M5 Connect | Remote control, handoff, sync, casting to known receivers | None | Device-to-device reachability over your tunnel | Devices converge after offline edits. All six directed handoffs pass, including failures and recovery |
| Research | Melody similarity, raga hints, journeys | None | Blind listening tests | Joins a milestone only after a test shows a benefit |

## M0 test checklist

Each result gets a status (Pass, Fail, Blocked or Deferred) plus evidence, impact and next action, with device, OS, architecture, build ID, backend and test file. A failure blocks only the work that depends on it. Compiling in CI is recorded separately from playing on a real device, and missing hardware is Blocked.

- [ ] Installable builds for Android (arm64), macOS and Windows from CI
- [ ] NewPipeExtractor play-through on your phone
- [ ] One hour of playback with the phone locked
- [ ] media\_kit vs mpv\_audio\_kit with real AAC and Opus files: 150 ms and 6 s ramps, seeking during a ramp, EQ plus limiter, same-album gapless, two-player crossfade, headphone and Bluetooth changes
- [ ] Time to first sound (cold and warm), memory, battery, installed size and total size including yt-dlp and Deno; budgets set after this baseline
- [ ] Shared cache failure cases: seek while saving, kill midway and resume, changed source version, low disk, no network, no home server; effect of downloads on playback
- [ ] Search, Now Playing and Queue prototypes with Malayalam and Tamil romanization, source labels, offline status, keyboard controls, screen-reader names, reduced motion and one-handed passage marking
- [ ] Extensibility: add one new provider and one playlist recipe without touching the player; an invalid recipe is rejected cleanly; document which plugins need an app rebuild
- [ ] Device-to-device reachability over your tunnel, probed without changing the server

Extra M0 checks: seek-while-saving and gapless transitions are tested through the local proxy (mpv sends parallel Range requests and needs exact Content-Length and Accept-Ranges), not only on local files. The two-player test includes Bluetooth route switching and rapid skipping with both players active, plus audio focus, memory and battery on the phone. Streaming and cache are proven first with a controlled audio file on a local server, then separately with YouTube, so a provider outage can’t hide a cache bug. Time to first sound is split into launch, lookup, first bytes, buffering and decoder start, with sample counts.

**M0 evidence (21 December 2026).** Earlier results count only where platform, binary and test file match.

| Test | Platform and device | Build and fixture | Expected | Observed | Status | Evidence | Next action |
| --- | --- | --- | --- | --- | --- | --- | --- |
| App compiles | Android arm64, macOS, Windows (GitHub runners) | PR 1, commit 82f897c | Debug build succeeds | All three built; Rust tests pass on Linux, macOS, Windows | Pass (compile only) | PR 1 checks | Merge PR 1 |
| Local AAC and Opus playback | Android phone | Not built for device yet | Audible playback and seek | Pending | Unrun (OnePlus 15R, Android 16; waiting on a playable build) | None | Run on your phone |
| Local AAC and Opus playback | Mac | Not run | Audible playback and seek | Pending | Blocked (Mac has no Xcode, 6.7 GB free) | None | Free space and install Xcode, or use a CI-built app |
| Local AAC and Opus playback | Windows PC | Not run | Audible playback and seek | Pending | Unrun | None | Run a CI-built app on your PC |
| EQ and live filter change | Linux desktop (not a target) | media\_kit 1.2.6, Phase 0 spike | Filter applies without restart | Worked | Pass on Linux only; does not count for targets | docs/phase0-findings.md | Repeat on each target |
| YouTube audio via yt-dlp | Mac | yt-dlp 2026.12.12 onedir + Deno, visionos client | Stream resolves and downloads | 1.6–2.3 s per track warm; full speed with 1 MiB chunks | Pass (small sample, one connection) | Mac findings, 16 Dec | Repeat inside the app through the proxy |
| YouTube audio via NewPipeExtractor | Mac JVM (not Android) | NewPipeExtractor 0.27.1 | Stream resolves | 2–4 s per track, chunked fetch identical | Pass on desktop only; does not count for Android | Mac findings, 16 Dec | Run on your phone |
| rustypipe audio | Mac | rustypipe 0.11.4 | Stream downloads | HTTP 403, signature extraction failed | Fail (decided: browsing only) | Mac findings, 16 Dec | None |
| Backend comparison media\_kit vs mpv\_audio\_kit | All three | Not run | See checklist | Pending | Unrun | None | Build comparison harness |
| Shared cache and proxy cases | Any | Not built | See checklist | Pending | Unrun | None | Build in M0 |
| Locked-phone hour, timing, memory, size, battery | Android, Mac, Windows | Not run | Baselines recorded | Pending | Unrun / Blocked on hardware | None | After device builds |
| UI prototypes | Any | Not started | See checklist | Pending | Unrun | None | Start with Search, Now Playing, Queue |
| Extensibility demo | Any | Not built | New provider and recipe without player change | Pending | Unrun | None | Build in M0 |
| Tunnel reachability between devices | Your devices | Not run | Reachability known | Pending | Unrun (no server change) | None | Probe when devices are available |
| AAC fixture decodes | Mac | Downloaded YouTube AAC, 7 min 10 s stereo | Complete decodable audio | Decoded fully, no errors; not listened to; Opus not checked | Pass (decode only) | M0-EVIDENCE.md on your Mac | Check Opus; listen in the app |
| Desktop helper size | Mac | yt-dlp onedir, Deno | Known disk footprint | yt-dlp 130 MB, Deno 98 MB unpacked | Pass (measured) | M0-EVIDENCE.md on your Mac | Count in the desktop size budget; download helpers on first use rather than bundling |

## Architecture and sources

The Phase 1 code stays. New parts are a library store, the shared cache, the recommender and a Connect layer, each behind existing or new traits.

```
Flutter UI, OS media controls, Android Auto
      | commands (id, queue revision)        ^ snapshots and events
      v                                      |
Rust session (engine) -----------------------+
  |- queue planner: priorities, linked tracks, album shuffle, fallback, repeat-N
  |- registry: MusicSource, StreamResolver, PlaylistProvider, AudioFilter
  |- shared cache + local proxy: per-provider chunks (1 MiB default), durable progress
  |- recommend: candidates -> filter -> score -> 69/31 mix, with reasons
  |- library: SQLite + FTS5 (recordings, assets, tags, marks, trims, listen events)
  `- connect: LAN / tunnel / hub transports; versioned records + event log

Player: media_kit baseline (mpv_audio_kit compared in M0) behind PlayerBackend
Desktop extractor: yt-dlp + Deno, own update lifecycle
Android extractor: NewPipeExtractor, bundled; fixes ship as a new signed app build
```

**Source capabilities**

| Source | Discover | Play | Cache | Save | Notes |
| --- | --- | --- | --- | --- | --- |
| YouTube Music | Yes (rustypipe) | Yes | Yes | Yes | Primary online path. Browsing and extraction fail separately and the app shows which is down |
| Regular YouTube | Yes | Yes | Yes | Yes | Alternate performances; labelled live, cover, remix or video |
| Pasted internet links | Direct audio links and supported sites | Yes | Where allowed | Complete files only | Live radio has no complete file; unsupported links get a clear message |
| Local folders | Yes | Yes | n/a | Already local | Exact local copy preferred when available |
| Navidrome | Yes | Yes | Yes | Original download; Save to home server through an authorised writable share | Stage, verify, publish, confirm indexing; pending jobs survive an unavailable share. No server change implied |
| Spotify | Import only | No | No | No | Personal history and playlists imported separately; matches previewed, unresolved kept, no silent cover or live substitutes |

“Yes” means intended capability. Actual availability is tracked per item, device and operation (playback, temporary buffering, persistent download, export, analysis, casting), and unavailable actions are explained. A different recording is never marked as a completed download. Private sideloading doesn’t remove YouTube’s or Spotify’s service restrictions. Milestones: YouTube Music, regular YouTube and pasted links in M1; Spotify playlist import, Save to home server and Navidrome in M2a; Spotify history import in M3.

**Interface.** Design starts alongside M0, building on the UI section of the [plan doc](https://claude.ai/artifact/9DhfBnoPj4Vpd1ytdE4tTg): Home, Search with paste-link, Library, Now Playing, Queue, Downloads, artist and album pages, playlists and synced lyrics. Desktop adds compact and always-on-top players and resizable queue and lyrics panels. Original script with optional romanization or translation; Malayalam, Tamil and Hindi rendering tested; screen-reader labels, contrast, reduced motion and visible alternatives to gestures.

**Swappable UI (decided).** The whole interface is one self-contained Flutter package (ui) that the rest of the app never depends on. It is built in layers, so you can replace all of it or just one part:

1. **Design tokens:** colours, fonts, spacing, corner radius and motion in one theme file. Changing these restyles the whole app.
2. **Components:** buttons, track rows, artwork, sliders, the mini player. Each is used everywhere, so changing one changes it on every screen.
3. **Blocks:** each screen is made of named slots (for example Now Playing = artwork, title, progress, controls, lyrics, queue preview). A registry maps each slot to the widget that fills it, so one block can be swapped or reordered without touching the rest.
4. **Screens and layouts:** phone, tablet and desktop arrangements of those blocks.

The UI only talks to the app through a fixed set of state objects and commands (player, queue, library, search, settings). The Rust engine and app logic never import UI code. A complete new look is a new skin that implements the same slots; the old one can stay as a fallback. Widget tests and screenshot (golden) tests per block catch accidental changes, each block can be previewed alone with sample songs, and CI fails if app logic imports UI code.

## Playback, cache, offline and privacy

**Shared cache.** The Rust proxy serves the player and the download manager from one cache. Chunk size is per provider (1 MiB default) with a sequential fallback. Progress is saved to disk, duplicate requests are merged, and a seek fetches its chunk first. A stream link is refreshed once on confirmed expiry, the asset identity is checked, and a persistent denial stops with a clear message. A failed request alone doesn’t count as expiry. Incompatible bytes are never joined.

**Offline.** Only complete, verified files count as offline. Two playlists can pin the same file; removing one keeps the other’s pin. The cache has a size limit, and lists show exact counts such as “38 of 40 ready”.

**Local proxy safety.** It serves only the current authorised media, stays on the device, uses short-lived session handles and never forwards arbitrary files or URLs. Stream addresses never reach logs, sync or backups.

**Private mode, end to end.** No durable listening events, no learning, no pending scrobbles, no history sync and no recent searches for the private session. The app says which outside requests still happen. Explicit saves and likes say they persist. A restart and reconnect must never upload private activity later.

**When things fail.** YouTube can change without warning, and a fix may be outside our control. When it does, the app names the failing part (browsing or audio), keeps the queue, plays saved and local music, and offers an exact local copy where one exists. With the tunnel down mid-song, playback continues from cache or pauses with a clear message, and resumes on reconnect only under the resume rule below.

## Behaviour rules settled before M1

**Private mode boundary.** Entering private mode snapshots the normal queue. Private queue changes and recommendation reasons stay in memory, and the normal session is restored on exit. Nothing private goes into recent items, playback checkpoints, sync, search history or analysis jobs. Temporary private audio is deleted on the next launch after a crash. Explicit Save and Like persist, and say so. The app lists which outside requests still happen and makes no forensic-erasure promise. Test: in private mode play and seek a distinctive track, force-close, reopen offline, reconnect, then check the normal queue, history, suggestions, pending scrobbles, sync outbox and cache index; repeat with an explicit Save.

**Resume after reconnect.** Playback resumes only if the session owner, play intent and queue entry still match, the output route is still appropriate and no sleep timer expired. Stale completion events are rejected. Test: disconnect mid-song, then pause, skip, unplug headphones, let the timer expire or hand off before reconnecting; none may restart the old track.

**Proxy handles.** The proxy serves a small set of session-scoped handles (current, next, preview, crossfade partner), revoked when no longer needed. Background Save jobs don’t stop when playback is cancelled.

**Byte identity.** Chunks are joined only when the refreshed source has the same format ID, content length and checksum of the first chunk. If identity is uncertain, the partial file restarts. Recording identity alone is not enough. Files are published only when complete and verified, and a crash between publishing the file and committing the database is reconciled on launch. Test: two playlists pin one file; remove one pin, fill the disk, restart; the other pin survives, and missing files are reconciled before offline counts are shown.

**End of queue.** Each queue has an explicit end behaviour: Stop, Continue radio or Play fallback playlist, so an endless radio tail can’t starve the fallback. A block affects automatic suggestions only; a track you pick by hand still plays. Explicit queue entries are kept, and an unavailable item says why.

**Design references in the repo.** Core screen flows and acceptance examples live in the repository’s docs folder, so building never depends on access to this doc.

## Queue, recommendations and history import

**Queue priority**, highest first: explicit user actions and protected pins; manual repeat and linked-track rules; recommendations; the end-of-queue fallback playlist. A stop timer overrides autoplay.

- If A links to B and you pick Play Next on C, C plays next and B stays pending
- Link cycles are rejected; tests cover a missing B, repeat-N, shuffled albums restored, and a fallback playlist that points back to itself
- Radio changes apply only to the expected queue revision, never during a drag, and never replace manual entries or the committed next song unless it was blocked
- Undoing feedback never reverts later manual edits

**Recommendations.** No AI chat model. Candidates come from YouTube Music radio, ListenBrainz, Last.fm, your history and forgotten favourites, later sound similarity and passage marks. They are filtered, scored on the device and mixed 69% familiar and 31% new by default, adjustable per session. The target relaxes when the pool is too small; an explicit block never relaxes.

- Each pick stores its reason, algorithm version, and whether it played manually or automatically
- Feedback is kept separately for a recording, an artist and a passage
- Controls: not now, never this artist, don’t learn from this session, freeze, reset learning, undo
- Frequently suggested songs rest; a skip during a call or a failed playback doesn’t count
- Built as its own crate (recommend), candidate sources as plugins, weights in one settings file

**History import.** YouTube Music first: Google Takeout watch history as JSON, matched by video ID, music entries only. With no play length, a Takeout entry counts as “heard before”, never as a full listen or a skip. Then Spotify (history and playlists as separate tasks), Apple Music and Last.fm. No sign-in; files read on the device; personal fields such as IP addresses ignored; preview, undo without erasing later app plays, overlap deduplication and a screen to fix unmatched songs.

**Passage marks** keep their own time base and are separate from generated song maps. They are re-aligned before reuse on a version with a video intro, and survive an analyzer change. Melody similarity works even when a mixed film song has no reliable raga label.

## Sync and Connect

**Sync** covers playlists, folders, tags, recipes, likes and opted-in history. It uses stable entry IDs, device IDs, operation IDs, deterministic ordering and deletion markers. Whole-playlist last-write-wins is not allowed.

| Data | Method |
| --- | --- |
| Playlists, folders, tags, recipes | Versioned records with stable entry IDs and defined merge rules |
| Likes | Versioned state |
| Listening history | Append-only events with unique IDs |
| Audio analysis | Versioned cache files |
| Audio files | Separate transfer with integrity checks |
| Position and live queue | Owned by the device that is playing |
| Volume, output, EQ per device | Stays on the device |

Tests: both devices end identical after concurrent moves, a delete against an edit, replayed operations and a long offline period. Automerge is evaluated only if these tests expose a need.

**Connect** keeps remote control, handoff, casting and synchronized rooms separate. The playing device owns the session. A handoff prepares the target muted, confirms it’s ready, then commits once with a unique handoff ID and epoch. Tests cover a lost acknowledgement after commit, stale remote commands, unavailable media, duplicate listening events, pairing revocation and all six directed handoffs between the three platforms. Ownership is reconciled before any retry. Transports are swappable (LAN, tunnel, hub); reachability over your tunnel is probed early without changing the server. Casting targets real receiver models once you name them.

**Conflict rules (one per case)**

1. Independent additions are all kept, ordered by position with stable entry IDs
2. Two moves of the same entry: the later logical timestamp wins; ties go to the lower device ID
3. A delete beats any edit made before the deleting device saw it
4. Undo is a new operation, never a rewind of history
5. Deletion markers are kept until every paired device acknowledges them, or 90 days; a device offline longer takes a full snapshot instead of a merge

In sync scope: playlists, folders, tags, recipes, likes, linked-track rules, passage marks, trims, identity corrections and opted-in history. Device-local: paths, credentials, EQ, output settings and download pins. Tests deliver operations in several orders with duplicates and check the actual playlist contents, not only that devices agree.

## Milestone details

**M2 imports, storage and restore.** Raw import records are kept apart from derived listening events. Undoing one import never deletes overlapping evidence from another import or a later real play. Tests cover partial overlap, unresolved matches and corrected identities. Save to home server keeps one job ID through retries; if the share drops after the file is published but before indexing, the existing file is reconciled before copying again. Restore on another OS remaps paths and asks for credentials instead of copying device secrets, and works with the original device unavailable.

**Smart playlists.** Rules on artist, singer, genre, language, year (film year separate from reissue), personal plays and provider popularity (kept separate), energy and offline status. Nested AND/OR, exclusions, missing values shown, sort order, target duration, refresh schedule and optional offline pinning. Test fixture: 45 minutes of pre-1990 Malayalam or Tamil, medium energy, at most two songs per singer.

**M3 worked example.** A is playing, B is buffered, C was queued by hand, D to F are suggestions. Liking A for its melody may change D to F; B and C stay. Undo never removes a later manual edit. Short-term session preference is kept apart from long-term taste. A Malayalam refrain can drive cross-language melody discovery without a named raga; raga labels are optional, mixed influences are allowed and human corrections are kept.

**M4 Lift fixture.** Mark 2:14 to 2:48. At 2:08 start a six-second rise from the reduced baseline to the chosen ceiling, hold, then fade back after 2:48. System volume never changes automatically. Tests cover seeking into a ramp, EQ plus crossfade, timer fade-out and route changes. Pulse works with no section analysis.

## Quality, releases and the friends beta

Personal development comes first. Sharing with about 10 friends is a proposed beta that starts only when you say so.

**Code quality (now)**

- Every change goes through a pull request with CI green on Android, macOS and Windows: format, lint with warnings as errors, unit, integration and widget tests
- Contract tests for every source and resolver; property and fuzz tests for anything that reads outside data (imports, lyrics, metadata, stream responses)
- Migration tests from every released version, backup and restore tests, cross-platform restore
- Dependency and licence checks on every build (cargo-deny, cargo-audit), pinned versions
- No secrets, stream links, tokens or personal data in logs, crash reports or the repo; release signing keys never reach pull-request builds
- Each experimental or risky feature has its own switch

**Releases**

- Semantic versions, changelog, beta channel before stable
- Desktop helpers (yt-dlp, Deno): release metadata and binaries verified against a signature from a trusted key, not only a checksum from the same place. Updates are staged, smoke-tested, switched atomically, and the last working version is kept. Tests cover interrupted updates, rejected files and an unreachable update source
- Android rollback: Android blocks installing a lower version, so a bad release is fixed by rebuilding known-good code with a higher version number and the same signing key, tested against the newer database. If a data snapshot must be restored, the app keeps a copy first and explains what newer edits could be lost
- The Android signing key must be backed up in your password manager and its recovery tested before any beta (not done yet). Each desktop helper’s trusted signing source is identified before the full updater is built; if verification can’t be established, the working version stays and a manual update path is offered

**Proposed friends beta**

- Access: collaborators on a personal-account private repo get write access, so friends would not be invited there. Proposed instead: a free GitHub organisation where friends get read-only access to a separate releases repository, or another private download location
- Updates: friends get update notification and install by hand. A public version-notice file is optional; it is itself public, so it is dropped if you want nothing public. Without it or an authenticated feed, how friends learn of updates is still open. No shared access token is ever bundled in the app
- Each friend’s library, history and settings stay on their devices; nothing is collected by default; crash reports are opt-in and redacted
- Friends get no access to your server, devices or listening history. Sharing Navidrome with someone would be a per-person guest grant under your server’s rules
- Without paid signing, Mac and Windows show first-launch warnings; costs are documented before any zero-cost promise
- Beta exit test: a friend installs without development access, updates from the previous release, and recovers from a deliberately failed update without losing a playlist

## After the core passes

A diagnostics screen for devices and sources with a redacted export, a storage view that explains why each file is kept, and “Play temporarily”, which restores the previous queue afterwards. Later still: optional hub, Discord status, customizable bottom bar, synchronized rooms.

## Change log from v2

1. Decision table and delivery plan now open the document; each decision carries a status
2. Player: media\_kit baseline with an M0 comparison against mpv\_audio\_kit, replacing the fixed “media\_kit through M3”
3. Extractors: the diagram now separates desktop helper updates from Android fixes, which need a new signed app build
4. Cache: chunk size is a per-provider default; “re-resolve on 403” became refresh once on confirmed expiry, check identity, stop on persistent denial
5. Sync: versioned records and an event log replace Automerge in the diagram; merge rules defined
6. Platforms: real playback on all three at every milestone, not only builds
7. Navidrome: HTTPS is the target; plain HTTP inside the tunnel is parked as your choice, not a default
8. “Never breaks” and “fixed within days” replaced by concrete degraded behaviour
9. Sources: regular YouTube, pasted links, Spotify import and Save to home server restored, with a capability table
10. Added: queue priority rules, end-to-end private mode, local proxy safety, offline acceptance tests, Takeout entries as “heard before” only
11. M3 gate: deterministic tests plus a reported listening experiment, replacing “beat plain radio in two weeks”
12. Releases: personal development separated from a proposed friends beta; fixed the GitHub access mistake (personal repos can’t give read-only access), Android rollback via a higher version, signed helper updates
13. Licensing settled: GPL-3.0, source attached to each release

**Amendments after the v2.1 reviews (Codex and Gemini, 21 December)**

1. M0 results carry Pass, Fail, Blocked or Deferred with evidence and next action; an M0 evidence table is filled in
2. M0 now requires real AAC and Opus playback on each platform, tests through the local proxy, and two-player tests with Bluetooth switching and rapid skips
3. Android Auto moved from M2a to M2b
4. Desktop helpers update simply in M0 and M1; the full signed atomic updater comes before the beta
5. New behaviour rules: private mode boundary, resume after reconnect, proxy handles, byte identity, end-of-queue choice, block scope
6. Composition and release-track identity restored; source matrix marked as intended and given milestones; Spotify playlist import separated from history import
7. Smart playlist rules and fixture, plugin metadata, design references kept in the repo
8. Written conflict rules and sync scope; M2 import and restore details; M3 worked example; M4 Lift fixture
9. Signing-key backup and helper signing source marked as not done; GPL rules out Apple’s App Store

## Appendix: how this plan came about

The Codex v1.0 spec contributed the identity model, Save states, failure states, handoff steps, smart playlists, timers, Indian music search and passage marks. Its weak points were research presented as milestones, a QuickJS plugin sandbox, all three platforms leading every milestone, and contradicting itself on YouTube.

| Gemini’s point | Outcome |
| --- | --- |
| mpv can’t do Lift or crossfade | Partly right; M0 compares backends. Pure-Rust decoding isn’t a quick fix (Symphonia’s Opus decoder isn’t usable yet and its AAC isn’t gapless) |
| No cookies is fragile | Fragile, but no sign-in in v1; extractors update separately on desktop |
| QuickJS sandbox | Cut |
| Sparse shared file | Solved by the Rust-owned cache and proxy |
| Hand-rolled sync, relays off | Versioned records with tests; tunnel reachability probed early |
| Memory and APK budgets | arm64-only APK; budgets set after the M0 baseline |
| Three platforms at every milestone | Android and Mac lead secondary features; core on all three |

Gemini’s features adopted: linked tracks, album shuffle, fallback playlist, repeat-N, ±10 s, jump to current track, gapless same-album runs (M1); Listen Later, tags, playlist folders, folder view, trims, two-line lyrics, scrobbling, stats, AutoEQ (M2). Hold-to-preview waits for two-player playback (M4). Discord status and a customizable bottom bar are later.

Sources: [Symphonia codec table](https://github.com/pdeljanov/Symphonia), [GitHub personal repo permissions](https://docs.github.com/en/repositories/managing-your-repositorys-settings-and-features/repository-access-and-collaboration/permission-levels-for-a-personal-account-repository), [Android versioning](https://developer.android.com/studio/publish/versioning), Codex’s final review and the v2 PDF (kept unchanged).
