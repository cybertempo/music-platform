# Publishing Xendale

## Music and services

Use Xendale with media you are entitled to access. Save, copy or share music
only where the rights holder and the service permit it or applicable law
allows it. Check [YouTube's terms](https://www.youtube.com/static?template=terms)
before using the integration. A public repository and an open-source licence
give no permission to retrieve music from a third-party service.

To disable YouTube discovery and streaming in a build, set all three switches
`YoutubeMusic`, `NewPipe` and `YtDlp` to `off` in
[feature.rs](../crates/core/src/feature.rs) and rebuild. These switches gate
registration of the catalogue and resolvers. They do not strip dependencies,
erase existing media or disable unrelated [online services](privacy.md).
Check the resulting build on a fresh device before distributing it.

## Before sharing changes

- Use fictional songs, generated artwork and synthetic fixtures with documented provenance.
  Keep recordings, signed playback addresses, cookies and personal screenshots out of Git.
- Use placeholder addresses under `.invalid`. Reproduce problems with dummy data.
  Review issue text, exports, logs and images for names, paths and device details.
- Keep signing files outside the checkout. Use the protected release environment described
  in [Releasing](releasing.md). If a credential is exposed, revoke it immediately.
  Removing a file from a later commit leaves earlier copies accessible.
- Run `python3 .github/scripts/check-public.py` on the staged snapshot and review the diff.
  This checks common patterns. It cannot establish copyright ownership or catch every secret.

## Before a release

- Check the [licence](../LICENSE), [native credits](../packages/ui/assets/Xendale-NOTICES.txt),
  Flutter notices, font licences and icon notices against the exact dependency versions.
  Check transitive dependencies and native binaries too. Run the repository's cargo-deny checks.
- Make the matching source, build instructions and applicable notices available alongside
  each release. Verify that the tag points to the signed build's source. For v0.1.3, use
  `cybertempo/music-platform` as the repository identity for attestation verification
  because that release predates the rename.
- Inspect the final APK and release assets for credentials, media and identifying data.
  Test the provider-disabled build separately from the standard build.

## Browser demo

Keep the demo on its own branch using FakeAppApi. Publish only the reviewed static
output on Vercel Hobby. Keep Git integration off. Use no functions, account credentials,
production APIs, remote media or analytics. Test the deployed page with external
connections blocked and check that it identifies the songs as fictional.
