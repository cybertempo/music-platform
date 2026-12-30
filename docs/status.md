# Feature status

*Last updated 29 December 2026.* The latest release is **0.1.2** (29 December 2026), for Android. It has not been tried on a real phone yet. Before it came **0.1.1** and **0.1.0**.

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
| Queue song menu, linked playlists, stop and loop points | Next update ([PR 88](https://github.com/cybertempo/music-platform/pull/88), [PR 91](https://github.com/cybertempo/music-platform/pull/91)). It upgrades the library one way, so older versions can't open it afterwards. |
| Queue rows: one dot to drag, three dots for a menu | Next update |
| Sleep timer | Being built |
| Playing without a gap between songs | Planned. The engine already looks up the next song early. |
| Crossfade | Planned |

## Finding music

| Feature | Status |
|---|---|
| Home with recent songs, likes and charts | Released |
| Home rows picked for the listener, familiar and new slider | Released |
| First-launch setup: languages and favourite artists | Next update |
| Moment mode: play for a mood or from a few songs | Next update |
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
| Right-to-left lyrics and titles | Next update |
| Saved songs as normal files in `Music/Xendale`, with cover, info and lyrics inside | Being built. On hold until the faults found by the reviews are fixed. |
| Removing saved songs | Being built |
| Sharper covers | Next update |
| Data saver: off by default, mobile data only or always | Next update |
| Making and editing playlists | Next update |
| Private mode, viewing and clearing history | Planned |
| Backup and restore | Planned |

## Sound

| Feature | Status |
|---|---|
| Headphone tuning and blind listening test | Released |
| Loud-volume warning | Released |
| Hearing check | Released, with known faults: it can close early, and it doesn't stop for calls |
| [Hearing check that sets the volume first](https://github.com/cybertempo/music-platform/pull/69) | In review |
| [Ten-band equalizer](https://github.com/cybertempo/music-platform/pull/68) | In review. Planned after 0.1.3. |
| Waves (working name): slowly raises and lowers the music, never above your own volume | Planned. The contract calls it `pulse`. |
| Matching songs to your step pace | Planned |
| Interval training | Planned |

## The app

| Feature | Status |
|---|---|
| Updates from inside the app | Released |
| Crash reports you copy yourself | Released |
| 20 colours | Released |
| Five tabs and a mini player on the phone, a grouped Settings with the gear icon, Back on the left | Released |
| Your own colour | Released |
| App icon | Released |
| Crash reports that name the part that failed | Released |
| [Diagnostics, and recovery that fits the cause](https://github.com/cybertempo/music-platform/pull/75) | In review. It has no screens yet. |
| macOS and Windows | Builds exist, but YouTube audio needs tools set up by hand |
| Android Auto, your own music server, several devices, casting | Planned |

## Next

Not released yet:

- [First-launch setup](https://github.com/cybertempo/music-platform/pull/81): choose languages and favourite artists, edit your taste, and play Home rows picked from it. Merged on main.
- Saved songs as normal files in `Music/Xendale`. Downloads wait for their turn after this.

Merged on main, for 0.1.3:

- [A like shows straight away on every open page](https://github.com/cybertempo/music-platform/pull/90).
- [Play after Android restarts the app](https://github.com/cybertempo/music-platform/pull/82): the song keeps its place and plays after the app is swiped away and reopened, instead of showing 0:00 and "Coming later".
- [Song menus on every song, queue menu, linked playlists and playlist editing](https://github.com/cybertempo/music-platform/pull/91). Released on main for 0.1.3, not yet tested on a phone.
- [Real playback device name](https://github.com/cybertempo/music-platform/pull/83), [sharp covers](https://github.com/cybertempo/music-platform/pull/84) and the [data saver's settings](https://github.com/cybertempo/music-platform/pull/89), off by default, [queue rows](https://github.com/cybertempo/music-platform/pull/85), [right-to-left lyrics](https://github.com/cybertempo/music-platform/pull/86), and [Moment mode's screens](https://github.com/cybertempo/music-platform/pull/87).

In review, not released:

- [Diagnostics and recovery that fits the cause](https://github.com/cybertempo/music-platform/pull/75).
- [Hearing check that sets the volume first](https://github.com/cybertempo/music-platform/pull/69). The new hearing check
  also limits how loud its beeps can be, and both headphone tests stop for calls, alarms and unplugged
  headphones until the listener continues.

Also planned: an audit of the app on Android, on an emulator and with a short manual checklist on a phone.

## Planned next

Agreed for after 0.1.2, in this order:

1. **Find a song's best part**, mainly from YouTube's "most replayed" data.
2. **Use it for Waves**, and possibly for the seek bar, crossfades and a short preview.
3. **"More like this part"**: recommendations based on the part a listener loves, and why.

Before Waves is built, a limiter has to be tested on Android, so that the swells can't get too loud. The
candidates are tried in this order: Android's own DynamicsProcessing with the current player, then
Media3 ExoPlayer, then mpv_audio_kit. Changing the player hasn't been decided.

## Known problems in 0.1.2

- After a menu action, the message covers the bottom tabs for about 4 seconds. Known small issue, planned for 0.1.3.
- After the app is swiped away while playing and reopened, the song can show 0:00 and Play can say "Coming later".
  Workaround: force stop the app, then open it from its icon. Fixed in [PR 82](https://github.com/cybertempo/music-platform/pull/82), for 0.1.3.
- The top of the player can say "This device" instead of the real output name. Fixed in [PR 83](https://github.com/cybertempo/music-platform/pull/83), for 0.1.3.
- The app has closed by itself at least once, in native code, on 0.1.0. 0.1.2 fixes the likely cause, but
  that fix hasn't been tried on a phone.
- When the app skips a song that can't be played, it doesn't say so on the screen.
- The hearing check can seem stuck on "Step 1 of 8" and then close. A fix is in review.
- The hearing check doesn't stop for calls, alarms or unplugged headphones, so a beep can still play.
  The listening test pauses for a call, but goes on while a navigation prompt lowers the sound, which
  can spoil an answer.

## Fixed in 0.1.2

These were found after 0.1.1 and fixed in [PR 76](https://github.com/cybertempo/music-platform/pull/76):

- A damaged file of a streamed song could be played and copied when the song was saved.
- A song's real end during a retry could leave the queue on the finished song.
- A dropped retry could leave the song on "buffering".
- An old error could count against a new start of the same song.
- Pressing Pause and then Play while the next song is being fetched could forget the next song.
- Settings going blank after coming back from an inner page ([PR 79](https://github.com/cybertempo/music-platform/pull/79)).
- The app closing by itself, Play after reopening, and the wrong version in crash reports ([PR 80](https://github.com/cybertempo/music-platform/pull/80)).
