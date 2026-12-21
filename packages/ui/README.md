# Luma UI preview

Use Flutter 3.50.3. From packages/ui/example run `flutter pub get` and
`flutter run -d chrome --no-web-resources-cdn`. Use the preview menu for
offline mode and to reject the next queue edit as stale. The fake advances
the transport without producing audio. Preview assets are bundled.

Run `flutter analyze` and `flutter test` in packages/app_api and packages/ui.
For intentional visual changes run `flutter test --update-goldens` in packages/ui
and review the image diffs. Do not use the update flag for verification.
