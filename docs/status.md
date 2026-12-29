# Feature status

*Last updated 29 December 2026.* The only release so far is **0.1.0** (24 December 2026), for Android.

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
| Swipe to open and close the song screen, song menu | Next update |
| Recovery when a stream breaks: up to four tries, from the same place in the song | Next update |
| [Volume that never goes up by itself](https://github.com/cybertempo/music-platform/pull/74), and is remembered after a restart | In review |
| Queue song menu, linked playlists, stop and loop points | Being built |
| Sleep timer | Being built |
| Playing without a gap between songs | Planned. The engine already looks up the next song early. |
| Crossfade | Planned |

## Finding music

| Feature | Status |
|---|---|
| Home with recent songs, likes and charts | Released |
| Home rows picked for the listener, familiar and new slider | Next update |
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
| Saving single songs for offline | Released, with a known fault when storage is nearly full |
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
| Your own colour | Next update |
| App icon | Next update |
| Crash reports that name the part that failed | Next update |
| [Diagnostics, and recovery that fits the cause](https://github.com/cybertempo/music-platform/pull/75) | In review. It has no screens yet. |
| macOS and Windows | Builds exist, but YouTube audio needs tools set up by hand |
| Android Auto, your own music server, several devices, casting | Planned |

## Before 0.1.1

The next version waits for the
[fixes from the 29 December audits](https://github.com/cybertempo/music-platform/pull/74). They cover
songs saved damaged when storage is nearly full, and the
[volume rule](decisions.md#nothing-automatic-raises-the-volume). Calls, unplugging and volume were tested
with simulated events only, not on a phone. Recovery when a stream breaks has already merged. It hasn't
been tried on a phone either.

The same pull request keeps one damaged crash record from hiding the others.

A third review of the newer code found more faults. None of them holds up 0.1.1, but four are
[known problems](#known-problems-that-011-will-still-have) in it.

After 0.1.1:

- Late "song ended", repeated "next song" and out-of-order position reports from the player are ignored.
  This is written too.
- The fixes from the third review.
- Saved songs as normal files in `Music/Xendale`.
- [Moment mode](https://github.com/cybertempo/music-platform/pull/66). It waits so that 0.1.1
  can go out first, and needs small fixes from the reviews. It has no screens yet.
- [Diagnostics and recovery that fits the cause](https://github.com/cybertempo/music-platform/pull/75).

The new hearing check comes after 0.1.1. It will limit how loud its beeps can be, and both headphone
tests will stop for calls, alarms and unplugged headphones until the listener continues. That part is
written but not in the pull request yet.

Also after 0.1.1 comes an audit of the app on Android, on an emulator and with a short manual checklist
on a phone.

## Planned next

Agreed for after 0.1.1, in this order:

1. **Find a song's best part**, mainly from YouTube's "most replayed" data.
2. **Use it for Waves**, and possibly for the seek bar, crossfades and a short preview.
3. **"More like this part"**: recommendations based on the part a listener loves, and why.

Before Waves is built, a limiter has to be tested on Android, so that the swells can't get too loud. The
candidates are tried in this order: Android's own DynamicsProcessing with the current player, then
Media3 ExoPlayer, then mpv_audio_kit. Changing the player hasn't been decided.

## Known problems in 0.1.0

- The app has closed by itself at least once, in native code. The cause isn't known yet. The next
  update makes the crash report detailed enough to find it.
- A song can stop with "Something went wrong" when the connection drops for a moment. Tapping Retry
  continues it. The next update recovers by itself.
- When the app skips a song that can't be played, it doesn't say so on the screen.
- The volume set in the app can jump up by itself. It goes back to full when the app restarts. If you
  turn it down while a navigation prompt plays, it returns to the earlier level afterwards.
- Music paused by a call can start again after the call, even if headphones were unplugged meanwhile.
- A song saved while storage is nearly full can be damaged and still be shown as saved.
- The hearing check doesn't stop for calls, alarms or unplugged headphones, so a beep can still play.
  The listening test pauses for a call, but goes on while a navigation prompt lowers the sound, which
  can spoil an answer.
- The hearing check can seem stuck on "Step 1 of 8" and then close.

## Known problems that 0.1.1 will still have

These need rare timing or a damaged file. Fixes are written for the update after 0.1.1, but an independent
review found faults in them, so they are being corrected first.

- If the file of a streamed song is damaged while the app has it open, the damage can be played, and
  copied when the song is saved.
- If a song reaches its real end while the app is trying to recover its stream, the queue can stay on
  the finished song.
- A recovery that is dropped partway can leave the song on "buffering". Pressing Play starts it again.
- If the same song is started again right after an error, the old error can be counted against the new
  start.
