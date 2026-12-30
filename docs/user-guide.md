# Xendale user guide

Xendale plays music from YouTube Music and from the files on your phone, with no ads and no
account. This guide is for the Android app, version 0.1.3.

The [changelog](../CHANGELOG.md) lists what each version adds, and [Feature status](status.md) shows what is still to come.

- [Install](#install)
- [Update](#update)
- [Find and play music](#find-and-play-music)
- [The queue](#the-queue)
- [Save songs for offline](#save-songs-for-offline)
- [Your own music files](#your-own-music-files)
- [Lyrics and credits](#lyrics-and-credits)
- [Playlists](#playlists)
- [Headphone tuning](#headphone-tuning)
- [Loud-volume warning](#loud-volume-warning)
- [Colours](#colours)
- [When something goes wrong](#when-something-goes-wrong)
- [What it can't do yet](#what-it-cant-do-yet)

## Install

You need an Android phone with a 64-bit ARM processor, which nearly every current phone has. It
has been tried on Android 16.

1. On the phone, open the [latest release](https://github.com/cybertempo/xendale/releases/latest)
   and download the file ending in `-android.apk`.
2. Open it. Android asks once whether your browser may install apps. Allow it, then go back and
   tap **Install**.
3. Open Xendale. There is nothing to sign in to.

If you had an early test build, uninstall it first. This is needed only once, because test builds
were signed differently.

Each release also has macOS and Windows files. They are early builds: they can't play YouTube
Music without extra tools set up by hand, so treat them as not ready.

## Update

The app looks for a new version each time it starts. A dot on the **Settings** gear means there is one.

1. Tap the **Settings** gear at the top right. The update is at the top. Tap it to see the details in a sheet.
2. Tap **Update**. The app downloads the new version, checks it, and opens Android's installer.
3. Confirm. The first time, Android asks you to let Xendale install apps.

Your likes, history, saved songs and settings stay.

> **Don't uninstall to update.** Uninstalling deletes everything the app has stored, including
> saved songs, and there is no backup to bring it back.

**Stable** is the normal channel. **Beta** also offers versions that are still being tried out.

## Find and play music

The bar at the bottom has five tabs: **Home**, **Search**, **Queue**, **Library** and **Downloads**.
**Settings** is the gear at the top right of each page, and **Back** is at the top left. The small player sits just above the tabs.

The first time you open Xendale, it asks which languages you listen to and which artists you like. Home then has rows picked from your answers. You can change them later under **Settings**, in **Your music taste**.

**Home** shows what you played recently, the songs you liked, and charts and new releases from
YouTube Music. Pull down to refresh.

Home also has rows picked for you: *Made for you*, *New from your artists*,
*Artists you might like* and *Popular in* your languages. They come from what you like and play.
A slider in **Settings** sets how much of *Made for you* is familiar and how much is new. It starts
at 69% familiar.

The three dots beside a song, in Search, Home, albums, playlists, Library, Downloads and the queue, open its actions: like it, play it next or add it to the queue, add it to a playlist, and more. You can do these without playing the song.

**Moment mode** plays for a mood or from a few songs you pick. Describe the moment in a few words, or turn it on and play a song or two, and it keeps going in that style. What you play in a moment doesn't change your general taste.

**Search** finds songs, albums, artists and playlists, as well as songs in the music folders you
added. The buttons under the box narrow the results to one kind. Tapping a song plays it and
queues the other results after it.

**The song screen.** Tap the mini player above the tabs to open it. From there you can seek, jump
ten seconds back or forward, like the song, save it, and open its lyrics, tuning and queue.

Swipe up on the mini player to open the song screen, and drag down to close it.
Tap the output name at the top for the volume. The three dots lead to the song's details, album
and artist.

**In the background.** Music goes on when you leave the app or lock the phone, with controls in the
notification and on the lock screen. Headset buttons work too. Playback pauses when headphones are
unplugged or a call comes in, and gets quieter while a navigation app speaks. When you reopen the
app, it shows the queue and song you left, paused.

> The app remembers its volume, never raises it by itself, and stays paused if you paused or unplugged
> during a call. If it can't read the saved volume, it starts at 30%.

## The queue

Open **Queue** to see what plays next. **(next update)** Swipe a song to the right to remove it. The menu beside each song can pin it, move it up or down, or
remove it. A pinned song is protected when automatic songs are refreshed.

Each queue row has one dot on the left to drag it, and three dots on the right for a menu. The menu can add a song or playlist after it, stop or loop the queue up to it without deleting the rest, add it to a playlist, like it, mark it *less like this*, ban it, or leave it out of automatic songs. **(next update)** *Less like this* makes a song and similar ones come up less often, but they can still appear. *Ban* means the app never picks that song. Banned songs will get a list of their own. A message after an action can cover the bottom tabs for a few seconds.

Tap **Shuffle** to change between off, songs, and whole albums kept in order. Tap **Repeat** to
change between off, all, and one song.

At the bottom, **When the queue ends** decides what happens next:

- **Stop** ends the music. This is how it starts.
- **Continue radio** goes on with similar songs from YouTube Music.
- **Play fallback playlist** lets you choose a playlist from your Library. If the list is empty, create a playlist first.

## Playlists

Create and edit your own playlists, and reorder or remove songs in them. Deleted playlists and songs can be put back with **Undo**. You can also copy an online playlist to your own. A playlist can be linked into the queue, so it plays in place.

## Save songs for offline

Tap the download button on the song screen. When it has finished, the song is under **Downloads**
and plays without a connection. The app saves the best audio YouTube Music gives without an
account, usually Opus at about 160 kbps.

In this version:

- Only the audio is saved. Lyrics you have opened before still show offline.
- Songs are kept in the app's private storage, so other music players can't see them.
- Songs are saved one at a time. There is no button for a whole playlist or album yet.
- A saved song can't be removed yet.
- Keep some storage free. A song saved while the phone is nearly full can be damaged, and the app
  still shows it as saved. This is fixed for new saves.

Songs you stream are kept for a while as well, so playing them again starts faster. That space never
goes over about 2 GB, and the oldest go first. Saved songs don't count towards it.

**Data saver** is in **Settings**. It is off by default. When you turn it on, you choose whether it applies on mobile data only or always.

## Your own music files

1. Open **Library**, then **Local files**, then **Add folder**.
2. Allow access to music when Android asks, and choose the folder.

The songs appear in **Local files** and in **Search**. MP3, FLAC, M4A, AAC, Ogg, Opus, WAV and AIFF
files work. Tap **Rescan** after adding files to a folder. The app only reads your files and never
changes, moves or deletes them. Removing a folder only takes it off the list.

## Lyrics and credits

Tap **Lyrics** on the song screen. When the timing is known, the current line is highlighted, and
tapping a line jumps to it. Lyrics and titles in right-to-left scripts, such as Arabic and Hebrew, read in the right direction. Lyrics come from LRCLIB, a free community database, so some songs have
none. **Settings** has a switch to turn lyrics off.

**Song details** shows the album, year, singers, composers and lyricists when MusicBrainz knows them.

## Headphone tuning

Tuning adjusts the sound of the headphones you have connected. Each pair keeps its own, and it
switches by itself. Find it in **Settings** under **Headphone tuning**.

**If your headphones have been measured**, search for the model, choose it, then choose what it
should sound like: *Neutral*, or another well-regarded headphone. The app says how close it can get.

**If they aren't listed**, tap **Mine isn't listed**, choose the type, and start the listening test.
You hear two versions of your music and say which is better. The result is an estimate made from
your answers.

**Tune it to my taste** runs the same test for measured headphones too. If you turn out to prefer the
original, nothing changes.

Tips:

- Hold **Original** to compare. Both sides play equally loud, so louder doesn't win by accident.
- Set the equalizer in your earbuds' own app to neutral, or the two will add up.
- Noise cancelling changes the sound, so *Off*, *On* and *Transparency* each keep their own tuning.
- **(next update, in review)** The earbud mode buttons go away. There is one tuning per device.
- If a Bluetooth or USB device is really a speaker, turn on **This is a speaker**.

Tuning changes the balance of bass, voices and treble. It can't change how wide the sound feels or
how well noise is blocked.

**Interruptions.** The hearing check doesn't stop for calls, alarms or unplugged headphones. If
one happens during it, cancel the check and start again. **(next update)** The new hearing check stops for them and waits until you continue. In the listening test, wait until a
navigation prompt has ended before you answer.

**(next update)** The new check starts with a test beep, so you can set your phone's volume first. Music stays muted during it, and the phone's volume goes back to where it was afterwards. It never raises the volume.

**Hearing check.** This optional check plays quiet beeps and gives a clearly weaker ear a little
help. It is not a medical test. It can seem stuck on "Step 1 of 8" and then close. That is a fault in the
app, not your hearing. A corrected version is in the next update.

## Loud-volume warning

The app estimates how loud you listen and shows a warning when it has been loud for a minute, or when
a week adds up to a lot. In **Settings** you can move the level it warns at, which starts at 85 dB, or
turn the warning off. It only warns. It never turns the music down.

It is an estimate, because a phone can't know how loud your headphones are. No warning doesn't mean
the level is safe.

## Colours

**Settings**, then **Appearance**, has 20 colours. You can also choose your own. Drag the handle at the top of the picker down to close it. If
it would make text hard to read, the app lightens it slightly.

## When something goes wrong

| What you see | What to do |
|---|---|
| "YouTube is blocking this network for now" | YouTube is asking this internet connection to prove it isn't a bot. Switch to mobile data or another Wi-Fi, or turn a VPN off. Saved songs and your own files still play. |
| "Something went wrong" while a song plays | Tap **Retry**. When the connection drops, the app tries again by itself for about 17 seconds and goes on from the same place. If that isn't enough, **Retry** also continues from there. |
| "Offline. Choose a saved track." | There is no connection. Play something from **Downloads** or **Local files**. |
| "This version is unavailable" | YouTube Music doesn't offer that recording here. Try another version from **Search**. |
| "This file was moved or deleted" | Rescan the folder in **Local files**. |
| "This source needs an update" | YouTube changed something. Look for a new version in **Settings**. |
| Likes and saved songs are gone, and **Crash reports** in Settings says "Library couldn't be opened" | Nothing was deleted, but changes won't be kept. Update the app if you can, and don't uninstall it. |
| Music stops when the screen is off | Some phones close apps to save battery. In Android's settings for Xendale, set battery use to unrestricted. |

**If the app closes by itself**, open **Settings**, then **Crash reports**, and tap
**Copy crash report**. Paste it into a message to whoever gave you the app, or into a
[GitHub issue](https://github.com/cybertempo/xendale/issues). Issues are public, so read the
report before posting it there. The app never sends it by itself.

## What it can't do yet

- Save whole playlists and albums for offline. Single songs can be saved.
- Remove a saved song.
- Play without the short gap between songs.
- Set an equalizer by hand. The **Equalizer** button leads to headphone tuning for now.
- Sleep timer, private mode, and viewing or clearing your listening history.
- Android Auto, casting, and playing across several devices.
- Back up your library or move it to another phone.
- Waves, a slow swell in the music's volume for workouts. It is planned. **Settings**, then **Passages & Waves**, shows its status.

[Feature status](status.md) shows which of these are already being worked on.
