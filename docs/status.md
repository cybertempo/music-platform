# Feature status

*Last updated 29 December 2026.* The only release so far is **0.1.0** (24 December 2026), for Android.

- **Released:** in the version you can download.
- **Next update:** merged into `main`, not released yet.
- **Engine ready:** merged, but there are no screens for it, so nobody can use it yet.
- **In review:** built, with an open pull request. It can still change.
- **Being built:** not in the repository yet.
- **Planned:** has a place in the [UI contract](ui-contract.md) and no working version.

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
| Recovery when a stream breaks | Being built |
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
| Importing listening history | Planned |

## Library and offline

| Feature | Status |
|---|---|
| Likes | Released |
| Saving single songs for offline | Released |
| Your own music folders | Released |
| Lyrics and song credits | Released |
| Saved songs as normal files in `Music/Xendale`, with cover, info and lyrics inside | Being built |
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
| Hearing check | Released, with a known fault: it can close early |
| [Hearing check that sets the volume first](https://github.com/cybertempo/music-platform/pull/69) | In review |
| [Ten-band equalizer](https://github.com/cybertempo/music-platform/pull/68) | In review |
| Running and workout modes | Planned |

## The app

| Feature | Status |
|---|---|
| Updates from inside the app | Released |
| Crash reports you copy yourself | Released |
| 20 colours | Released |
| Your own colour | Next update |
| App icon | Next update |
| Crash reports that name the part that failed | Next update |
| Diagnostics and automatic recovery | Being built |
| macOS and Windows | Builds exist, but YouTube audio needs tools set up by hand |
| Android Auto, your own music server, several devices, casting | Planned |

## Known problems in 0.1.0

- The app has closed by itself at least once, in native code. The cause isn't known yet. The next
  update makes the crash report detailed enough to find it.
- A song can stop with "Something went wrong" when the connection drops for a moment. Tapping Retry
  continues it.
- When the app skips a song that can't be played, it doesn't say so on the screen.
- The hearing check can seem stuck on "Step 1 of 8" and then close.
