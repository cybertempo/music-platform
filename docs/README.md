# Xendale documentation

| If you want to | Read |
|---|---|
| Install and use the app | [User guide](user-guide.md) |
| Know what the app stores and who it talks to | [Privacy](privacy.md) |
| See what works today and what is coming | [Feature status](status.md) |
| See what changed in each version | [Changelog](../CHANGELOG.md) |
| Understand how the code fits together | [Architecture](architecture.md) |
| Build, test and change the code | [Development](development.md) |
| Know why it is built this way | [Decisions](decisions.md) |

Reference for specific jobs:

- [Features are plug and play](features.md): add a feature or turn one off.
- [UI contract](ui-contract.md): everything the screens may read and ask for.
- [Releasing](releasing.md): the signing key, publishing a version, in-app updates.
- [App name and icon](../branding/README.md): change either in one place.
- [Phase 0 findings](phase0-findings.md): the measurements behind the first decisions.
- [Luma handoff](design/luma/Luma-Master-Handoff.md): the original design brief for the screens.
  A record from December 2026, not a description of the app today.

## Keeping this current

- A change people can see updates the [user guide](user-guide.md) if it describes that part, and
  adds a line under *Unreleased* in the [changelog](../CHANGELOG.md).
- A feature that merges, or moves from "engine ready" to "usable", moves its row in
  [Feature status](status.md).
- A new outside service, permission or kind of stored data updates [Privacy](privacy.md).
- A new crate or a change in who owns what updates [Architecture](architecture.md).
- A fault found in a released version goes under *Known problems* in [Feature status](status.md), and
  in the user guide if people can work around it. It leaves both when the fix is released.
- A choice that would puzzle the next reader gets an entry in [Decisions](decisions.md).
- On release, *Unreleased* in the changelog becomes that version, and the "next update" notes in
  the user guide lose their label.

These pages are public. Keep people's names, devices, servers and networks out of them.
