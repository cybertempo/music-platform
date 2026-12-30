# Development

## What you need

| Tool | Version | For |
|---|---|---|
| Rust | 1.89 or newer, with `clippy` and `rustfmt` | Everything |
| Flutter | 3.50.3, the version CI uses | App and screens |
| `flutter_rust_bridge_codegen` | 2.13.0 | Only after changing `app/rust/src/api` |
| JDK 17 and the Android SDK | | Android builds |
| Xcode | | macOS builds |
| Visual Studio with C++ | | Windows builds |

On Linux the app also needs:

```sh
sudo apt-get install libmpv-dev libgtk-3-dev ninja-build clang cmake pkg-config
```

## Run it

```sh
git clone https://github.com/cybertempo/music-platform
cd music-platform/app
flutter pub get
flutter run -d <device>     # an Android phone, macos, windows or linux
```

Flutter builds the Rust part by itself. For Android, add the target once:
`rustup target add aarch64-linux-android`.

A build you make yourself is signed with a debug key, so it can't replace an installed release and
never offers updates.

**Only the screens**, with sample songs and no Rust or network:

```sh
cd packages/ui/example
flutter pub get
flutter run -d chrome --no-web-resources-cdn
```

**YouTube audio on desktop** needs a helper that isn't shipped yet. Point the app at a Python with
yt-dlp installed, and at the folder that holds Deno:

```sh
export MUSIC_YTDLP_PYTHON=/path/to/python3
export MUSIC_YTDLP_DENO_DIR=/path/to/folder
```

Without it, search and local files still work.

## Where things are

```text
crates/              the Rust engine, one crate per job (see architecture.md)
app/rust             the bridge between Rust and Flutter
app/lib              app shell: adapter, player, Android services, updater
app/android          Kotlin: NewPipe, output and volume, crash records, installer
packages/app_api     the UI contract in Dart, and FakeAppApi
packages/ui          the screens
branding/            app name and icon
docs/                this documentation
spikes/              early experiments, kept as evidence and not part of the app
```

## Check a change

CI runs all of this on every pull request, except for changes that touch only documentation.

```sh
# Rust, from the repository root
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo deny check                         # needs cargo-deny

# App
python3 branding/apply.py --check
cd app
flutter analyze
flutter test
flutter test integration_test -d linux   # or another device

# UI packages
cd ../packages/app_api && dart analyze --fatal-infos && dart test
cd ../ui && flutter analyze --fatal-infos && flutter test --exclude-tags golden
```

CI then builds the Android, macOS and Windows apps and keeps them for 14 days under the run's
artifacts.

- **Picture tests** in `packages/ui/test/goldens` are recorded on macOS, because fonts are drawn
  differently elsewhere. After an intended change, run `flutter test --update-goldens` on a Mac and
  look at every picture that changed.
- **Live tests** contact real services and are skipped by default. Run one by name, for example
  `cargo test -p music-engine --test taste_live -- --ignored --nocapture`.

## Generated files

Don't edit these by hand.

| Files | Made by | After changing |
|---|---|---|
| `app/lib/src/rust/`, `app/rust/src/frb_generated.rs` | `flutter_rust_bridge_codegen generate` in `app/` | `app/rust/src/api` |
| `app/lib/api/unsupported_commands.dart` | `python3 app/tool/gen_unsupported_commands.py` from the root | Commands in `packages/app_api` |
| Icon files, `brand.xml`, `brand.dart` | `python3 branding/apply.py` | `branding/` |

## Add something

- **A feature.** Give it its own place and a line in `feature.rs`: [Features are plug and play](features.md).
- **Something the screens can see.** It needs a row in the [UI contract](ui-contract.md) first, in the
  same pull request.
- **A database change.** Add a migration at the end of `crates/library/src/schema.rs`, and never edit
  an old one.
- **A sound filter.** Implement `AudioFilter` using only FFmpeg's `equalizer`, or Android goes silent.

A bug fix comes with a test that fails without it.

## Pull requests

- Work on a branch and open a pull request into `main`. The owner merges.
- Keep a pull request to one subject, and say what was tested and what wasn't. Phone behaviour in
  particular often can't be tested in CI.
- The repository is public. Never commit keys, personal details, or anything about someone's server
  or network.
- Update the docs in the same pull request: [what goes where](README.md#keeping-this-current).

Publishing a version is described in [Releasing](releasing.md). A release builds only Android unless
the **desktop** option is ticked when the workflow starts.
