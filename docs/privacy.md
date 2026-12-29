# Privacy

Xendale has no account, no ads and no analytics. What you play stays on your device. This page
lists what is stored, and every outside service the app contacts.

## What the app contacts

| Service | When | What it receives |
|---|---|---|
| YouTube and YouTube Music | Home, search, opening an artist, album or playlist, streaming, saving | The search or item asked for. You are not signed in. |
| Google's image servers | Showing covers | The address of the picture |
| [LRCLIB](https://lrclib.net) | Opening a song's lyrics | Title, artist, album, length |
| [MusicBrainz](https://musicbrainz.org) | Opening a song's details | Title, artist and length, or the recording's code (ISRC) |
| [AutoEq](https://github.com/jaakkopasanen/AutoEq), on GitHub | Using headphone tuning | Which measurement file to download |
| GitHub Releases | At each start, and when you check for updates | The request itself |

As with any website, each service also sees your internet address. The app never tells LRCLIB or
MusicBrainz who is listening or what else was played. Each song is looked up once and the answer is
kept.

Opening Home contacts YouTube Music even if you only play your own files. YouTube can still
recognise a connection by its address and habits, as it can in a browser that isn't signed in.

All of these use encrypted connections. The only unencrypted one is inside the phone itself, between
the player and the app's own cache.

## What is stored on the device

| What | Where |
|---|---|
| Liked and blocked songs, listening history, settings, lyrics and credits already looked up | `library.db` in the app's private data |
| Saved songs | The `offline` folder in the app's private data |
| Songs streamed recently, up to about 2 GB | The app's cache, which Android may clear |
| Covers taken from your own files | The app's cache |
| Notes about the last crashes and, from the next update, the last 40 playback problems | The `crash` folder in the app's private data |
| A random ID for this installation | `install_id` in the app's private data |

A song enters the history after 30 seconds of listening. The history feeds *Recently played* and the
picks on Home. The random ID names the device in that history. It says nothing about the phone and is
not sent to anyone.

There is no private mode yet, and no way to view or clear the history other than clearing the app's
storage in Android, which deletes everything.

Android's cloud backup and phone-to-phone copy are switched off for Xendale, so the history doesn't
reach a Google account. It also means the library doesn't follow you to a new phone.

## Crash reports

Crash and playback notes stay on the device until you tap **Copy crash report** and paste them somewhere. The
report holds the app version, the system version, and details of recent errors. Web addresses in it
are cut to the site's name, because links to songs contain access codes. File names can still
appear, so read it before sharing it publicly.

**(next update)** The report also lists recent playback problems: when each happened, what went wrong,
the place in the song, and the kind of connection (Wi-Fi, mobile data, VPN). Those notes leave out song
names, links and file names.

## Android permissions

| Permission | Why |
|---|---|
| Internet | Search, streaming, covers, lyrics, updates |
| Music and audio (storage on Android 12 and older) | Reading the music folders you add. Asked only then. |
| Foreground service, wake lock | Playing with the screen off |
| Install packages | Opening the installer for an update. Android always asks you to confirm. |

The app doesn't ask for your contacts, location, microphone or camera.
