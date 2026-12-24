# Contract proposals

The v0.7 contract resolves the Offline Library ID, waveform reads and EQ ranges.

For adapter review, the UI treats SourceStatus.retryAfter as an absolute UTC
epoch timestamp in milliseconds. The engine owns retry scheduling. If a provider
supplies a delay, convert it once when publishing the status.

## Headphone tuning · v0.8

Online lookups are controlled by the engine, but AppApi has no corresponding preference read or command. Could the adapter expose that setting and its destination? Until then the offline message opens Source status. The UI does not read the Rust setting or create a substitute preference.
