# Feature status

*Last updated 30 December 2026.* The latest release is **0.1.3** (30 December 2026), for Android. It has not been tried on a real phone yet. Before it came **0.1.2**, **0.1.1** and **0.1.0**.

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
| Queue song menu, linked playlists, stop and loop points | Released |
| Queue rows: one dot to drag, three dots for a menu | Released |
| Sleep timer | Being built |
| Playing without a gap between songs | Planned. The engine already looks up the next song early. |
| Crossfade | Planned |

## Finding music

| Feature | Status |
|---|---|
| Home with recent songs, likes and charts | Released |
| Home rows picked for the listener, familiar and new slider | Released |
| First-launch setup: languages and favourite artists | Released |
| Moment mode: play for a mood or from a few songs | Released |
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
| Right-to-left lyrics and titles | Released |
| Saved songs as normal files in `Music/Xendale`, with cover, info and lyrics inside | Being built. On hold until the faults found by the reviews are fixed. |
| Removing saved songs | Being built |
| Sharper covers | Released |
| Data saver: off by default, mobile data only or always | Released |
| Making and editing playlists | Released |
| Private mode, viewing and clearing history | Planned |
| Backup and restore | Planned |

## Sound

| Feature | Status |
|---|---|
| Headphone tuning and blind listening test | Released |
| Loud-volume warning | Released |
| Hearing check | Released, with known faults: it can close early, and it doesn't stop for calls. Replaced by the new check, merged for 0.1.4. |
| [Hearing check that sets the volume first, and stops for calls](https://github.com/cybertempo/xendale/pull/69) | Merged for 0.1.4. The screens for it come in their own pull request. |
| [Ten-band equalizer](https://github.com/cybertempo/xendale/pull/68) | Engine ready, for 0.1.4. The screen isn't built yet. |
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
| [Diagnostics, and recovery that fits the cause](https://github.com/cybertempo/xendale/pull/75) | Merged for 0.1.4. Its screens are not built yet. |
| Ban and "less like this" | Merged for 0.1.4 ([PR 92](https://github.com/cybertempo/xendale/pull/92)). Until its screens come, the menu keeps the old words. |
| Liked songs: one entry per recording | Merged for 0.1.4 ([PR 99](https://github.com/cybertempo/xendale/pull/99)) |
| Chosen songs start sooner | In review ([PR 94](https://github.com/cybertempo/xendale/pull/94)) |
| Stored details, old covers and update files are cleaned up | In review ([PR 95](https://github.com/cybertempo/xendale/pull/95)) |
| One headphone tuning per device | In review ([PR 96](https://github.com/cybertempo/xendale/pull/96)). Merge after PR 92 and PR 75. |
| Equalizer tunings by genre, and several named tunings | In review ([PR 97](https://github.com/cybertempo/xendale/pull/97)). Engine and app side; the screen comes separately. |
| macOS and Windows | Builds exist, but YouTube audio needs tools set up by hand |
| Android Auto, your own music server, several devices, casting | Planned |

## Next

Not released yet:

- Saved songs as normal files in `Music/Xendale`. Downloads wait for their turn after this.
- For 0.1.4, merged: "Ban" replaces "Don't recommend", with a list of banned songs that the app never picks. "Dislike" becomes "less like this": the song and similar ones come up less often, but can still appear ([PR 92](https://github.com/cybertempo/xendale/pull/92)).
- For 0.1.4, not built yet: Downloads moves into Library and loses its own tab. Selecting and grouping songs in the queue, keeping the order you tapped them in. Ungrouping returns each song to its old neighbours.
- For 0.1.4: Moment mode is an icon in the song view, not a Home tile. Swiping a queue song to the right removes it.
- [Ten-band equalizer](https://github.com/cybertempo/xendale/pull/68) is merged for 0.1.4, but its screen isn't built yet.
- For 0.1.4, in review: the earbud mode buttons go away, with one tuning per device ([PR 96](https://github.com/cybertempo/xendale/pull/96)); genre tunings and several named tunings in the equalizer ([PR 97](https://github.com/cybertempo/xendale/pull/97)); faster starts for chosen songs ([PR 94](https://github.com/cybertempo/xendale/pull/94)); and cleanup of stored details and old files ([PR 95](https://github.com/cybertempo/xendale/pull/95)).
- Liked songs shows each song once, and a like shows on every copy of it ([PR 99](https://github.com/cybertempo/xendale/pull/99)). Merged for 0.1.4.

Merged for 0.1.4, screens not built yet:

- [Diagnostics and recovery that fits the cause](https://github.com/cybertempo/xendale/pull/75). Playback recovers according to what failed, and reports say which part failed.

In review, not released:

- The repository's new name and the public-files check with licence notices ([PR 93](https://github.com/cybertempo/xendale/pull/93), [PR 100](https://github.com/cybertempo/xendale/pull/100)).

Also planned: an audit of the app on Android, on an emulator and with a short manual checklist on a phone.

## Planned next

Agreed for after 0.1.4, in this order:

1. **Find a song's best part**, mainly from YouTube's "most replayed" data.
2. **Use it for Waves** (planned after 0.1.4, once the volume limiter and the best-part finder are both done), and possibly for the seek bar, crossfades and a short preview.
3. **"More like this part"**: recommendations based on the part a listener loves, and why.

Before Waves is built, a limiter has to be tested on Android, so that the swells can't get too loud. The
candidates are tried in this order: Android's own DynamicsProcessing with the current player, then
Media3 ExoPlayer, then mpv_audio_kit. Changing the player hasn't been decided.

## Known problems in 0.1.3

- The app has closed by itself at least once, in native code, on 0.1.0. 0.1.2 and 0.1.3 include a fix for the
  likely cause, which hasn't been tried on a phone.
- When the app skips a song that can't be played, it doesn't say so on the screen.
- The hearing check can seem stuck on "Step 1 of 8" and then close. The new hearing check, merged for 0.1.4, fixes this.
- The hearing check doesn't stop for calls, alarms or unplugged headphones, so a beep can still play. The
  new hearing check, merged for 0.1.4, stops for both headphone tests.
  The listening test pauses for a call, but goes on while a navigation prompt lowers the sound, which
  can spoil an answer.

## Fixed in 0.1.2

These were found after 0.1.1 and fixed in [PR 76](https://github.com/cybertempo/xendale/pull/76):

- A damaged file of a streamed song could be played and copied when the song was saved.
- A song's real end during a retry could leave the queue on the finished song.
- A dropped retry could leave the song on "buffering".
- An old error could count against a new start of the same song.
- Pressing Pause and then Play while the next song is being fetched could forget the next song.
- Settings going blank after coming back from an inner page ([PR 79](https://github.com/cybertempo/xendale/pull/79)).
- The app closing by itself, Play after reopening, and the wrong version in crash reports ([PR 80](https://github.com/cybertempo/xendale/pull/80)).
