# Changelog

What changed in each version, for people who use the app. Every release on GitHub also lists its pull
requests.

## Unreleased

Merged after 0.1.3 and waiting for the next version.

### Added

- Ban a song, so the app never picks it, and mark a song *less like this*, so it comes up less often. (#92)
- Playback recovers in the way that fits what failed, and crash and error reports say which part failed. (#75)
- The equalizer's engine: ten bands, presets and a saved curve for each output. Its screen comes later. (#68)

### Changed

- The hearing check sets your phone's volume first, shows its progress, and stops for calls, alarms and unplugged headphones. (#69)
- "Dislike" is now "less like this", and "Don't recommend" is now "Ban". (#92)

### Fixed

- Liked songs lists each song once, even when YouTube Music has it more than once. A like shows on every copy. (#99)

## 0.1.3 (30 December 2026)

Song menus everywhere, playlists, Moment mode, and first-launch setup.

### Added

- First launch asks which languages you listen to and which artists you like, and Home has rows picked from your answers. You can edit your taste later. (#81)
- Moment mode plays for a mood or from a few songs you pick, apart from your general taste. (#66, #87)
- Song menus on every song in Search, Home, collections, Library, Downloads and the queue. (#91)
- Queue rows have one dot to drag and three dots for a menu. A queue entry can be stopped or looped, and playlists can be linked into the queue. (#85, #88, #91)
- Create and edit playlists, copy online playlists, and undo deletions. (#91)
- A data saver, off by default. (#84, #89)
- Right-to-left lyrics and titles follow their own writing direction. (#86)

### Changed

- Covers are sharper. (#84)
- A like shows straight away on every open page. (#90)
- The player shows the real name of your output instead of "This device". (#83)

### Fixed

- After the app is swiped away while playing and reopened, the song keeps its place and plays, instead of showing 0:00 and "Coming later". (#82)

[Release and files](https://github.com/cybertempo/xendale/releases/tag/v0.1.3)

## 0.1.2 (29 December 2026)

The phone's new layout, and fixes for playback, the Settings screen and crashes.

### Changed

- Five tabs at the bottom of the phone, a mini player above them, and Settings through the gear icon at the top right. Settings is grouped, and update details open in a sheet. (#78)
- The workout pulse controls are called Waves. (#78)

### Fixed

- A saved song that is damaged while it plays is no longer played from the damaged part. That part is fetched again. (#76)
- When a song really ends while its stream is loaded again, the queue goes on to the next song. (#76)
- A recovery that is dropped half-way no longer leaves the song loading for ever. (#76)
- Pressing Pause and then Play while more songs are fetched no longer forgets the next song. (#76)
- Old reports from the player, such as an old "ended", a repeated "next song", an old position or an old error, no longer change the song that is playing now. (#76)
- Settings no longer goes blank below a section after you come back from an inner page or another tab. (#79)
- The app no longer closes by itself when Android closes its main window while the music plays on. Play works after reopening the app. Crash reports show the right version number. (#80)

[Release and files](https://github.com/cybertempo/xendale/releases/tag/v0.1.2)

## 0.1.1 (29 December 2026)

Fixes for playback, saving and the volume, and the first home rows picked for you.

### Added

- Home rows picked for you: *Made for you*, *New from your artists*, *Artists you might like* and
  *Popular in* your languages. A slider in Settings sets how much is familiar. (#62)
- Swipe up from the small player to open the song screen, and drag down to close it. A menu there
  leads to the song's details, album and artist. (#71)
- Choose your own colour in Appearance. (#71)
- An app icon, including Android's themed icons. (#70)

### Changed

- Back returns to the page you came from, where you left it. (#71)
- Crash reports name the part that failed and list every way the app was closed. (#67) They also hold the
  last 40 playback problems, without song names. (#73)
- Updates are checked for the right app, a newer version and the right signature before the installer
  opens. (#64)

### Fixed

- When the connection drops, the song tries again by itself, up to four times, and goes on from the same
  place. Before, it stopped with "Something went wrong". (#73)
- A stream that is cut off no longer skips the rest of the song. (#73)
- The volume set in the app is remembered after a restart, and nothing automatic plays louder than your
  last choice. Before, it went back to full. (#74)
- After a call, music goes on only if the call was what stopped it. It stays paused if you paused it or
  unplugged your headphones meanwhile. (#74)
- Songs are no longer saved damaged when storage is nearly full. Damaged or missing parts are fetched
  again. (#74)
- A slow album, home page or like no longer replaces something you chose after it. (#74)
- One damaged crash record no longer hides the others. (#74)
- An old update download can't overwrite a newer one. (#74)
- The app starts even when its storage can't be read. (#74)
- Pausing right after pressing play works. (#64)
- Tapping the second copy of a song in a list starts that copy. (#64)
- After a restart, the app opens on the last song chosen, not the one before. (#64)
- Songs enter the history only after real listening, not after seeking. (#64)
- Damaged pieces of a partly loaded song are fetched again. (#64)
- Failed lyrics lookups wait before trying again. (#60)
- The app no longer shows up twice in Android's recent apps. (#65)

### For developers

- Blocked songs are read back after a restart. There is no button to block a song yet. (#60)
- First-launch setup for languages and artists: the engine and contract are in, the screens aren't. (#62)
- CI runs every check on each pull request, scans dependencies, and uses pinned actions. (#61, #63)
- `branding/` is the one place for the app's name and icon. (#70)

[Release and files](https://github.com/cybertempo/xendale/releases/tag/v0.1.1)

## 0.1.0 (24 December 2026)

The first signed release, for Android.

- Search and play YouTube Music with no account and no ads. Albums, artists, playlists, charts and new
  releases.
- A queue you can reorder, pin, shuffle and repeat, with radio when it ends.
- Playback in the background, with notification, lock screen and headset controls.
- Save songs to play them offline.
- Play your own music files from folders you choose.
- Lyrics that follow the song, and song credits.
- Headphone tuning for each pair, with a blind listening test, an optional hearing check and a
  loud-volume warning.
- 20 colours.
- Updates from inside the app, and crash reports that stay on the phone until you share them.

[Release and files](https://github.com/cybertempo/xendale/releases/tag/v0.1.0)
