use serde::{Deserialize, Serialize};

pub type Result<T, E = Error> = std::result::Result<T, E>;

/// Typed errors shared by every plugin. Strings are human-readable detail only;
/// callers branch on the variant, never on the text.
#[derive(Debug, Clone, PartialEq, thiserror::Error, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Error {
    #[error("network error: {message}")]
    Network { message: String },
    /// The device is offline or the source's server is unreachable.
    #[error("offline")]
    Offline,
    #[error("rate limited")]
    RateLimited { retry_after_ms: Option<u64> },
    #[error("not found: {what}")]
    NotFound { what: String },
    #[error("unavailable: {reason:?}")]
    Unavailable { reason: UnavailableReason },
    #[error("authentication required")]
    AuthRequired,
    #[error("cancelled")]
    Cancelled,
    /// The plugin does not implement this optional operation.
    #[error("unsupported: {operation}")]
    Unsupported { operation: String },
    /// The extractor no longer understands the upstream service (signature
    /// extraction failed, every format 403s, ...). Updating it may fix this.
    #[error("extractor outdated ({extractor}): {message}")]
    ExtractorOutdated { extractor: String, message: String },
    #[error("i/o error: {message}")]
    Io { message: String },
    #[error("invalid input: {message}")]
    Invalid { message: String },
    #[error("internal error: {message}")]
    Internal { message: String },
    /// A queue or playlist edit was based on an old revision. The caller shows the
    /// current snapshot and lets the user retry.
    #[error("stale revision (current is {current})")]
    StaleRevision { current: u64 },
    /// The edit would create a loop (for example linked tracks A→B→A).
    #[error("cycle rejected")]
    CycleRejected,
    /// The provider wants this network to prove it isn't a bot ("Sign in to confirm
    /// you're not a bot"). Saved, local and server music still play.
    #[error("the provider is blocking this network (bot check)")]
    BlockedByProvider { retry_after_ms: Option<u64> },
    /// The listener allows this only on Wi-Fi, and the device is on mobile data.
    #[error("waiting for Wi-Fi")]
    NeedsWifi,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UnavailableReason {
    Region,
    AgeRestricted,
    Private,
    Removed,
    PremiumOnly,
    Other,
}

impl Error {
    pub fn unsupported(operation: impl Into<String>) -> Self {
        Self::Unsupported {
            operation: operation.into(),
        }
    }
    pub fn not_found(what: impl Into<String>) -> Self {
        Self::NotFound { what: what.into() }
    }
    pub fn invalid(message: impl Into<String>) -> Self {
        Self::Invalid {
            message: message.into(),
        }
    }
    pub fn internal(message: impl Into<String>) -> Self {
        Self::Internal {
            message: message.into(),
        }
    }

    /// Whether retrying the same call later could succeed.
    pub fn is_retryable(&self) -> bool {
        matches!(
            self,
            Self::Network { .. } | Self::Offline | Self::RateLimited { .. }
        )
    }

    /// Whether another resolver/source might succeed where this one failed.
    pub fn should_fall_back(&self) -> bool {
        matches!(
            self,
            Self::ExtractorOutdated { .. }
                | Self::Unsupported { .. }
                | Self::RateLimited { .. }
                | Self::BlockedByProvider { .. }
        )
    }
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Self::Io {
            message: e.to_string(),
        }
    }
}
