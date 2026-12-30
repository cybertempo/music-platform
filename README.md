# Xendale

A music app for Android with no ads and no account. It plays YouTube Music and your own files, saves
songs for offline, and tunes the sound to your headphones. The engine is written in Rust, and the app
around it in Flutter.

[Download the latest version](https://github.com/cybertempo/music-platform/releases/latest) ·
[User guide](docs/user-guide.md) · [What works today](docs/status.md) · [Changelog](CHANGELOG.md)

<p>
  <img src="packages/ui/test/goldens/song-reference.png" width="240" alt="Song screen with sample music">
  <img src="packages/ui/test/goldens/headphoneTuning-phone-dark.png" width="240" alt="Headphone tuning">
  <img src="packages/ui/test/goldens/colour-picker.png" width="240" alt="Choosing a colour">
</p>

*Pictures from `main`, with sample songs. Some of it isn't in the released version yet.*

## Permitted use

Use only music you have permission to access and save. Follow each provider's terms.
The [GPLv3 licence](LICENSE) covers the software. Rights to music remain with its owners.
See [publishing safeguards and provider switches](docs/public-repository.md).

## What it does

- **Plays:** YouTube Music and local files, with a queue you can reorder, radio, and background
  playback.
- **Works offline:** saved songs and your own folders need no connection.
- **Fits your headphones:** published measurements for known models, and a blind listening test for
  the rest.
- **Keeps to itself:** no account, ads or analytics. See [what it contacts and stores](docs/privacy.md).

## How it is built

| Part | What it is |
|---|---|
| [`crates/`](crates) | The Rust engine: queue, playback decisions, cache, library, recommendations, tuning |
| [`app/`](app) | The Flutter app: the Rust bridge, the player, Android services, updates |
| [`packages/app_api`](packages/app_api) | The contract between engine and screens |
| [`packages/ui`](packages/ui) | The screens, replaceable as a whole or block by block |

Music sources, audio extractors and sound filters are plugins behind Rust traits, and every feature
can be switched off in one file. [Architecture](docs/architecture.md) has the full picture, and
[Decisions](docs/decisions.md) explains why.

## Work on it

```sh
cargo test --workspace      # the engine
cd app && flutter run       # the app, on a connected device
```

[Development](docs/development.md) covers setup, checks and pull requests. All documentation is listed
in [docs/](docs/README.md).

## Licence and credits

Xendale is licensed under GPL-3.0-only. It uses [rustypipe](https://crates.io/crates/rustypipe) and
[NewPipeExtractor](https://github.com/TeamNewPipe/NewPipeExtractor). See the [component credits](packages/ui/assets/Xendale-NOTICES.txt).

Headphone measurements come from [AutoEq](https://github.com/jaakkopasanen/AutoEq) and the people who
measured them. They are downloaded when a listener uses headphone tuning; none are stored in this
repository. Lyrics come from [LRCLIB](https://lrclib.net) and credits from
[MusicBrainz](https://musicbrainz.org).

This is an independent project, not connected to YouTube or Google.
