# app

The Xendale app: the shell that starts the Rust engine and connects it to the player, the phone and
the screens.

| Folder | Contents |
|---|---|
| `lib/main.dart` | Start-up: engine, player, Android services, screens |
| `lib/api/` | `EngineAppApi`, which implements the UI contract on top of the engine |
| `lib/player/` | media_kit, and the bridge that carries commands and events |
| `lib/platform/` | Notification, audio focus, outputs, crash records, NewPipe |
| `lib/update/` | In-app updates |
| `rust/` | The bridge crate, and the list of plugins in this build |
| `android/` | The Kotlin side |

The Dart package is still called `music_app`. The name people see comes from
[`branding/`](../branding/README.md).

Set-up, commands and generated files: [Development](../docs/development.md).
