# Decisions

Why Xendale is built the way it is. Newer choices can replace older ones: edit the entry and say what
changed.

## Rust decides, Flutter plays and draws

*December 2026.* Queue, library and network logic live in Rust, where they can be tested without a
phone. The player stays in Flutter because media_kit already works on every target. The split is
strict: Rust owns what plays, and Flutter owns the real position. Without it, both sides would keep
their own idea of the current song and drift apart.

## Finding music and fetching audio are separate

*December 2026.* Tests showed that rustypipe searches YouTube Music well but its audio links are
refused, while NewPipeExtractor and yt-dlp deliver audio. So `MusicSource` and `StreamResolver` are
different traits. When YouTube changes something, usually only one of them has to be replaced. The
measurements are in [Phase 0 findings](phase0-findings.md).

## Audio goes through a local cache

*December 2026.* A plain download from YouTube ran at about 41 KB/s, while 1 MiB pieces ran at full
speed. The player can't ask in pieces, so the engine does it and serves the player from `127.0.0.1`.
Saving a song and seeking then come almost for free, because they share the same pieces.

## Every device fetches for itself

*December 2026.* No server ever contacts YouTube on a listener's behalf. A shared address is likely
to be blocked, and that would stop everyone at once.

## Best quality by default

*December 2026.* The app takes the best audio available without an account. Nothing may lower it to
start faster. Anything that saves data has to be chosen by the listener and is off by default.

## No AI model in recommendations

*December 2026.* Picks are scored from likes, plays, and chosen artists and languages. This works on
the phone, costs nothing, sends nothing anywhere, and can be tested. The starting mix is 69% familiar
and 31% new, and the listener can change it. Every number is in `crates/recommend/src/weights.rs`.

## Features are switches in the code, not on a server

*December 2026.* Every feature can be turned off in one file before building. A hosted service for
switches was considered and dropped: it would add an account, a network call and a dependency. The
switches aren't shown to listeners. Only real personal choices become settings.

## The screens can be replaced

*December 2026.* The screens live in their own package and know only the [UI contract](ui-contract.md).
The engine and the screens are built separately, and either can change without waiting for the other.

## Android first

*December 2026.* The first release is for Android. macOS and Windows build and are tested in CI, but
YouTube audio there needs a helper that isn't packaged yet. There is no iOS version: the part that
fetches audio has no iOS equivalent, and installing outside the App Store needs a paid account.

## Updates come from GitHub Releases

*December 2026.* Releases are free to publish and need no account to download. Android accepts an
update only if it is signed with the same key, so the key is the real protection. It is kept in a
protected environment that only `main` can use, after the owner approves.

## Headphone tuning works for any headphone

*December 2026.* Measurements exist for many models but never for all. Measured models use published
curves from AutoEq, and everything else uses a blind listening test, clearly labelled an estimate. The
curves are downloaded when needed and not stored in this repository.

## Volume is never called safe

*December 2026.* A phone can't know how loud a headphone is at the ear. The app may say "this may be
too loud", but it never says that a level is safe.

## Nothing automatic raises the volume

*December 2026. Released in 0.1.1.* The volume the listener last chose is the ceiling
for music, and muting counts as a choice. A sudden jump can hurt, so a prompt may lower the music for a
moment, but ending it must not bring back an older, louder level. The choice is saved across restarts.
If the saved value can't be read, music starts at 30%. The code is `app/lib/player/master_volume.dart`:
anything automatic can only set a share of the chosen volume.

The hearing check's beeps are separate from the music volume, because the check needs known levels. They
have a fixed limit of their own, about 85 dB by estimate. That is in the new hearing check, merged for 0.1.4.

## Every feature ships complete

*December 2026.* A feature is released when it works in full, not as a simple first version that is finished later. A smaller version would be used as if it were the real one, so the next release waits instead.

## Ban and less like this are different

*December 2026. Planned for 0.1.4.* "Less like this" makes a song and similar ones come up less often, but they can still appear. "Ban" means the app never picks that song. The two are kept apart because a listener who dislikes a song once may still want it later, while a banned song should never come back.

## A decode error during a recovery doesn't end it

*December 2026.* While a broken song is being loaded again, the player can still report that it can't
decode the old stream. That error is about the stream being replaced, so the recovery goes on. If the
new stream can't be decoded either, its own error stops playback at once. An audit listed this as a
fault. It was kept on purpose and has a test in `crates/engine/tests/recovery_races.rs`.

## A saved song is shared once, when it is finished

*December 2026. Being built.* Saved songs will go to `Music/Xendale`, a folder other apps can write to.
An earlier design kept working on the files there, and every audit found another way that could damage
or delete a file that wasn't the app's. So a song is now finished in private storage and copied out
once. After that the app touches it only when the listener asks.

This has costs. A crash in the middle of the copy may leave an incomplete file behind, because the app
doesn't delete a file it can't prove it made. The song is then saved again under the next free name, such
as "Name (2)". A save can take up to 10 seconds longer while it waits for
the cover or lyrics. Lyrics found later show in the app, and go into the file only if the listener
chooses to change songs they already have.

## The app ID and music folder never change

*December 2026.* The name and icon can change at any time from `branding/`. The Android app ID
`dev.cybertempo.xendale` stays, because a new one would be a different app to Android: no updates, and
everyone's library left behind.

## GPL-3.0

*December 2026.* rustypipe and NewPipeExtractor are GPL-3.0, so the app is too.
