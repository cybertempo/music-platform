# Features are plug and play

Every feature can be taken out, put back or swapped without editing the rest of the app.

## Turning one off

Change `on` to `off` on its line in `crates/core/src/feature.rs` and build. That file is the
only list. These switches are for whoever builds the app: listeners never see them.

## Adding one

1. **Give it its own place.** A new crate, or its own file if it is small. It talks to the rest
   through the traits in `crates/core` (`MusicSource`, `StreamResolver`, `PlaylistProvider`,
   `AudioFilter`) or its own API file in `app/rust/src/api`. It never reaches into another feature.
2. **Add its line** to `crates/core/src/feature.rs`.
3. **Check it once, where it starts:**
   - a source or resolver: where it is registered (`app/rust/src/plugins.rs`, `api/engine.rs`);
   - something the engine does by itself: `self.has(Feature::X)` before it starts;
   - a command: return `Error::unsupported` when it is off;
   - something the Flutter app starts: `api.has('id')` in `main.dart`.
   - a screen: its `UiCapability`, listed in `capabilities()` in `main.dart`.
4. **Decide what is left when it is off.** Never delete the listener's data, and never stop music
   they already saved from playing.
5. **Test it.** `crates/engine/tests/features.rs` already searches and plays with each feature off
   in turn. Add a test for what your feature does when it is off.

## Reporting what goes wrong

Every module reports to one place, `crates/diagnostics`, and needs no code of its own for it:

- `tracing::warn!(error = %e, "couldn't save the queue")` becomes a report. Add
  `code = "queue_not_saved"` for a name that stays the same when the words change.
- Add `report = "recovered"` when the module got over it by itself.
- `tracing::info!` is only a line in what led to a later problem.
- In Flutter: `reporter.report('updates', 'update_failed', error)`.

Of the fields only `error`, `resolver`, `plugin`, `chunk` and `kind` are kept, and links, file
names, addresses and long IDs are taken out of every text. Still, don't put a song, a search or
a file in the message. Reports stay on the device until the listener copies or saves them.

`auto_recovery` (a broken song is tried again) and `diagnostics` (the reports) are two features.
Without the first, a broken song stops with its reason. Without the second, nothing is recorded
except crashes, and a broken song still says what is wrong.

## Settings are separate

Only a real personal choice gets a setting in the app, next to the thing it changes:

| Setting | Read | Command |
|---|---|---|
| Lyrics | `features` (id `lyrics`) | `setFeature` |
| Languages and favourite artists | `taste` | `setTasteLanguages`, `setTasteArtist` |
| Familiar or new songs in "Made for you" | `session` | `setMixRatio` |
| Headphone tuning, per device | `tuning` | `setTuningEnabled` |
| Equalizer | `eq` | `setEq` |
| Mobile data when YouTube refuses the Wi-Fi | `blockedNetwork` | `setMobileDataWhenBlocked` |
| Loud-volume warning | `loudness` | `setLoudnessWarnings` |
| Data saver | `dataSaver` | `setDataSaver` |

If the feature is off in the build, its setting does nothing and shouldn't be shown.
