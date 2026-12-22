# Releasing and in-app updates

Installed apps check this repository's GitHub Releases once per launch (and on
"Check for updates"). When a newer version exists they show "Update available":

- **Android**: tapping Update downloads the APK, checks it against the release's
  published SHA-256 and hands it to Android's installer, which asks the user to
  confirm. Android only accepts it if it is signed with the same key as the
  installed app, so likes, history and settings stay.
- **macOS / Windows**: Update opens the release page to download the new version.

Test builds from the `ci` workflow (debug-signed) never offer updates.

Channels: `stable` sees releases like `1.2.0`; `beta` also sees `1.3.0-beta.1`.

## One-time setup: the release signing key (owner only)

The key proves an update really comes from the owner. **If it is lost, installed
apps can't be updated any more** (everyone would have to uninstall and lose their
local data), so keep a backup. Nothing here installs software: `openssl` ships with
macOS.

1. Create the key in Terminal (choose a long password when asked):

   ```sh
   mkdir -p ~/LumaKey && cd ~/LumaKey
   openssl req -x509 -newkey rsa:4096 -sha256 -days 10000 -nodes \
     -subj "/CN=Luma release" -keyout key.pem -out cert.pem
   openssl pkcs12 -export -inkey key.pem -in cert.pem -name luma \
     -keypbe AES-256-CBC -certpbe AES-256-CBC -macalg sha256 \
     -out luma-release.p12
   rm key.pem
   ```

2. Back up `~/LumaKey/luma-release.p12` and the password somewhere safe that isn't
   this Mac (a password manager, or a USB stick kept elsewhere).

3. Add four repository secrets at
   **Settings → Secrets and variables → Actions → New repository secret**:

   | Name | Value |
   |---|---|
   | `ANDROID_KEYSTORE_BASE64` | run `base64 -i ~/LumaKey/luma-release.p12 \| pbcopy`, then paste |
   | `ANDROID_KEYSTORE_PASSWORD` | the password |
   | `ANDROID_KEY_ALIAS` | `luma` |
   | `ANDROID_KEY_PASSWORD` | the same password |

   Secrets are encrypted, never shown in logs, and not given to pull requests from
   forks. Never commit the key or paste it anywhere else.

## Publishing a release

1. **Actions → release → Run workflow**, enter the version (e.g. `1.0.0`, or
   `1.1.0-beta.1` for beta testers only) and run it.
2. It builds Android (signed with the release key; the build fails if the APK is
   debug-signed), macOS and Windows, then creates the release `v<version>` with
   each file and its `.sha256`.
3. Apps pick it up the next time they start.

Versions must always go up. To roll back, publish the old code under a higher
version number.

The first release has to be installed by hand (uninstall the test build first,
since its key differs). Every release after that installs over it.
