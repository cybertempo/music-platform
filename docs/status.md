# Feature status

*Last updated 29 December 2026.* The latest release is **0.1.1** (29 December 2026), for Android. It has not been tried on a real phone yet. Before it came **0.1.0** (24 December 2026).

- **Released:** in the version you can download.
- **Next update:** merged into `main`, not released yet.
- **Engine ready:** merged, but there are no screens for it, so nobody can use it yet.
- **In review:** built, with an open pull request. It can still change.
- **Being built:** not in the repository yet.
- **Planned:** agreed on, with no working version. Most have a place in the [UI contract](ui-contract.md).

## Playing

| Feature | Status |
|---|---|
| Search and play YouTube Music | Released |
| Album, artist and playlist pages | Released |
| Queue: reorder, pin, remove, shuffle, repeat | Released |
| Radio when the queue ends | Released |
| Background playback, lock screen, headset buttons | Released |
| Pausing for calls and unplugged headphones | Released |
| Reopening where you left off | Released |
| Swipe to open and close the song screen, song menu | Released |
| Recovery when a stream breaks: up to four tries, from the same place in the song | Released |
| Volume that never goes up by itself, and is remembered after a restart | Released |
| Queue song menu, linked playlists, stop and loop points | Being built |
| Sleep timer | Being built |
| Playing without a gap between songs | Planned. The engine already looks up the next song early. |
| Crossfade | Planned |

## Finding music

| Feature | Status |
|---|---|
| Home with recent songs, likes and charts | Released |
| Home rows picked for the listener, familiar and new slider | Released |
| First-launch setup: languages and favourite artists | Engine ready |
| [Moment mode](https://github.com/cybertempo/music-platform/pull/66): play for a mood or from a few songs | In review |
| Learning from skips, reasons for each pick | Planned |
| Finding a song's best part, mainly from YouTube's "most replayed" data | Planned |
| "More like this part": songs like the part you love, and why you love it | Planned |
| Importing listening history | Planned |

## Library and offline

| Feature | Status |
|---|---|
| Likes | Released |
| Saving single songs for offline | Released. Fixed in 0.1.1 for new saves. |
| Your own music folders | Released |
| Lyrics and song credits | Released |
| Saved songs as normal files in `Music/Xendale`, with cover, info and lyrics inside | Being built. On hold until the faults found by the reviews are fixed. |
| Removing saved songs | Being built |
| Sharper covers and a data saver | Being built |
| Making and editing playlists | Being built |
| Private mode, viewing and clearing history | Planned |
| Backup and restore | Planned |

## Sound

| Feature | Status |
|---|---|
| Headphone tuning and blind listening test | Released |
| Loud-volume warning | Released |
| Hearing check | Released, with known faults: it can close early, and it doesn't stop for calls |
| [Hearing check that sets the volume first](https://github.com/cybertempo/music-platform/pull/69) | In review |
| [Ten-band equalizer](https://github.com/cybertempo/music-platform/pull/68) | In review |
| Waves (working name): slowly raises and lowers the music, never above your own volume | Planned. The contract calls it `pulse`. |
| Matching songs to your step pace | Planned |
| Interval training | Planned |

## The app

| Feature | Status |
|---|---|
| Updates from inside the app | Released |
| Crash reports you copy yourself | Released |
| 20 colours | Released |
| Your own colour | Released |
| App icon | Released |
| Crash reports that name the part that failed | Released |
| [Diagnostics, and recovery that fits the cause](https://github.com/cybertempo/music-platform/pull/75) | In review. It has no screens yet. |
| macOS and Windows | Builds exist, but YouTube audio needs tools set up by hand |
| Android Auto, your own music server, several devices, casting | Planned |

## Next

Written and reviewed, planned for the update after 0.1.1:

- Late "song ended", repeated "next song" and out-of-order position reports from the player are ignored.
- The fixes from the third review, and one more: pressing Pause and then Play while the next song is still
  being fetched no longer forgets the next song. Downloads wait for their turn after this.
- Saved songs as normal files in `Music/Xendale`.

In review, not released:

- [Moment mode](https://github.com/cybertempo/music-platform/pull/66). It has no screens yet.
- [Diagnostics and recovery that fits the cause](https://github.com/cybertempo/music-platform/pull/75).
- [Hearing check that sets the volume first](https://github.com/cybertempo/music-platform/pull/69). The new hearing check
  also limits how loud its beeps can be, and both headphone tests stop for calls, alarms and unplugged
  headphones until the listener continues.

Also planned: an audit of the app on Android, on an emulator and with a short manual checklist on a phone.

## Planned next

Agreed for after 0.1.1, in this order:

1. **Find a song's best part**, mainly from YouTube's "most replayed" data.
2. **Use it for Waves**, and possibly for the seek bar, crossfades and a short preview.
3. **"More like this part"**: recommendations based on the part a listener loves, and why.

Before Waves is built, a limiter has to be tested on Android, so that the swells can't get too loud. The
candidates are tried in this order: Android's own DynamicsProcessing with the current player, then
Media3 ExoPlayer, then mpv_audio_kit. Changing the player hasn't been decided.

## Known problems in 0.1.1

- Settings can go blank below a section after you come back from an inner page or another tab, if you
  scrolled first. Closing and reopening the app brings it back. A fix is ready, not released.
- The app can close by itself when Android closes its main window while the music keeps running in the
  background, for example after the app is swiped away while paused. Seen on a computer; the exact
  trigger on a phone is a best guess. A fix is ready, not released.
- Crash reports show the wrong app version. A fix is ready, not released.
- The app has closed by itself at least once, in native code, on 0.1.0. The cause isn't known yet. The
  crash report in 0.1.1 names the part that failed, so a new report should say more.
- When the app skips a song that can't be played, it doesn't say so on the screen.
- The hearing check can seem stuck on "Step 1 of 8" and then close. A fix is in review.
- The hearing check doesn't stop for calls, alarms or unplugged headphones, so a beep can still play.
  The listening test pauses for a call, but goes on while a navigation prompt lowers the sound, which
  can spoil an answer.

## Found after 0.1.1, not yet fixed in a release

These need rare timing or a damaged file. Fixes are written and have passed review. They are planned for
the update after 0.1.1.

- If the file of a streamed song is damaged while the app has it open, the damage can be played, and
  copied when the song is saved.
- If a song reaches its real end while the app is trying to recover its stream, the queue can stay on
  the finished song.
- A recovery that is dropped partway can leave the song on "buffering". Pressing Play starts it again.
- If the same song is started again right after an error, the old error can be counted against the new
  start.
- Pressing Pause and then Play while the next song is being fetched can forget the next song.
