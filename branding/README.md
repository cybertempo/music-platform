# App name and icon

Everything people see as the app's name or icon comes from this folder. To change either:

1. Edit the files here:
   - `brand.json`: the name, and the icon's background colour.
   - `icon.svg`: the icon's mark, without its background. Or delete it and add `icon.png`
     (square, transparent, 432 px or larger).
   - `icon-themed.svg` or `icon-themed.png` (optional): the shape for Android's one-colour
     themed icons. Without it, an SVG icon is reused in one colour, and a PNG icon has no
     themed version.
2. Run `python3 branding/apply.py` from any folder. It needs only Python 3.
3. Commit this folder together with the files it changed. CI fails if they don't match.

Android launchers crop icons to different shapes, so keep the mark inside the middle 61% of
the canvas (a circle 66 wide on the 108-wide canvas).

SVGs may use `path`, `circle`, `rect` and `g` with solid colours, strokes, opacity and
`translate`/`rotate`/`scale`. Anything else (gradients, text, CSS) stops the script with a
message; use a PNG for those.

## What a new name does not change

These are identities, not labels, and stay as they are on purpose:

- The Android app ID, `dev.cybertempo.xendale`. A new ID would be a different app to Android:
  no updates, and everyone's library left behind.
- The music folder, `Music/Xendale` (`musicFolderName` in `app/lib/main.dart`), so songs
  already saved there are still found.
- Release file names, the signing key's name, and the name sent to lyrics and metadata services.

The macOS and Windows builds don't use this yet; they keep Flutter's defaults until they ship.
