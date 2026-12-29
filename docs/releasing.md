# Releasing and in-app updates

Installed apps check this repository's GitHub Releases once per launch (and on
"Check for updates"). When a newer version exists they show "Update available":

- **Android**: tapping Update downloads the APK, checks it against the release's
  published SHA-256, checks that it is a newer version of this app signed by the same
  owner, and hands it to Android's installer, which asks the user to
  confirm. Android only accepts it if it is signed with the same key as the
  installed app, so likes, history and settings stay.
- **macOS / Windows**: Update opens the release page to download the new version.

Test builds from the `ci` workflow (debug-signed) never offer updates.

Channels: `stable` sees releases like `1.2.0`; `beta` also sees `1.3.0-beta.1`.

## One-time setup (owner only)

The key proves an update really comes from the owner. **If it is lost, installed
apps can't be updated any more** (everyone would have to uninstall and lose their
local data), so keep a backup. Nothing here installs software: `openssl` ships with
macOS.

### 1. Protect `main`

**Settings → Rules → Rulesets → New branch ruleset**: target the default branch;
turn on *Restrict deletions*, *Block force pushes* and *Require a pull request
before merging*. Add a tag ruleset for `v*` with *Restrict deletions* and
*Block force pushes*. Then nothing reaches `main` (where releases are built)
without a pull request you merge.

### 2. Create the key

In Terminal (choose a long password; you'll type it a few times):

```sh
mkdir -p ~/XendaleKey && cd ~/XendaleKey
openssl req -x509 -newkey rsa:4096 -sha256 -days 10000 \
  -subj "/CN=Xendale release" -keyout key.pem -out cert.pem
openssl pkcs12 -export -inkey key.pem -in cert.pem -name xendale \
  -keypbe AES-256-CBC -certpbe AES-256-CBC -macalg sha256 \
  -out xendale-release.p12
rm key.pem
openssl x509 -in cert.pem -noout -fingerprint -sha256
```

`key.pem` is encrypted with your password while it exists. The last line prints
the certificate fingerprint (`sha256 Fingerprint=AB:CD:…`) for step 4.

Back up `xendale-release.p12` and the password somewhere that isn't this Mac (a
password manager, or a USB stick kept elsewhere).

### 3. Create the protected environment

**Settings → Environments → New environment**, name it `release`:
- *Required reviewers*: yourself. Every release then waits for your approval.
- *Deployment branches and tags*: *Selected branches*, add `main`.

### 4. Put the key in the environment (not in repository secrets)

In the `release` environment, add **environment secrets**:

| Name | Value |
|---|---|
| `ANDROID_KEYSTORE_BASE64` | run `base64 -i ~/XendaleKey/xendale-release.p12 \| pbcopy`, then paste |
| `ANDROID_KEYSTORE_PASSWORD` | the password |
| `ANDROID_KEY_ALIAS` | `xendale` |
| `ANDROID_KEY_PASSWORD` | the same password |

and one **environment variable**: `RELEASE_CERT_SHA256` = the fingerprint from
step 2. The release refuses an APK whose signature doesn't match it.

Only a workflow running on `main`, after your approval, can read these. Never
commit the key or paste it anywhere else.

## Publishing a release

1. **Actions → release → Run workflow** on `main`, enter the version (e.g. `1.0.0`, or
   `1.1.0-beta.1` for beta testers only) and run it.
2. It runs the tests, builds Android (plus macOS and Windows if you tick
   **desktop**) without the key, then
   waits for your approval in the `release` environment. After you approve, a
   small separate job signs the Android app and checks the certificate, and the
   release `v<version>` is created with each file, its `.sha256` and a build
   provenance attestation (`gh attestation verify <file> -R cybertempo/music-platform`).
3. Apps pick it up the next time they start.

Versions must always go up, counting beta versions: after `1.3.0-beta.1`, the next one is
`1.3.0-beta.2` or higher, not `1.2.1`. The workflow refuses anything else, because phones
that already have a later build couldn't install it. If it says that something was
released after the run was created, start a new run instead of running the old one again.
To roll back, publish the old code under a higher
version number.

The first release has to be installed by hand (uninstall the test build first,
since its key differs). Every release after that installs over it.
