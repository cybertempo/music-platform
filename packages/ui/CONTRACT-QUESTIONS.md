# Contract proposals

The v0.7 contract resolves the Offline Library ID, waveform reads and EQ ranges.

For adapter review, the UI treats SourceStatus.retryAfter as an absolute UTC
epoch timestamp in milliseconds. The engine owns retry scheduling. If a provider
supplies a delay, convert it once when publishing the status.
