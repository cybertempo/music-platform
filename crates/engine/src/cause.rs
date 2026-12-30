//! Why a song stopped, and what helps against that. Each cause has its own answer: waiting
//! gets over a lost signal, but makes a rate limit longer and does nothing for a song that
//! was removed.

use std::time::Duration;

use music_cache::{CacheError, FetchError};
use music_core::{Error, PlayerErrorKind};

use crate::media::cache_error;
use crate::player_error;
use crate::trouble::RECOVERY_DELAYS;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Cause {
    /// The device has no network.
    NoInternet,
    /// The stream can't be reached or stopped coming.
    Network,
    /// The link was refused: it expired, or the provider doesn't want us.
    Refused,
    RateLimited {
        after: Option<Duration>,
    },
    /// The provider wants proof that this network isn't a bot.
    Blocked {
        /// It was refused more than once; asking before that is pointless.
        after: Option<Duration>,
    },
    /// The file arrived in full but the player can't make sense of it.
    Unreadable,
    /// Removed, region-locked, file gone: nothing helps.
    Gone,
    /// An error inside the app.
    Internal,
    /// The player failed without saying why.
    Unknown,
}

/// The longest a song waits for a provider. Above it, saying so is better.
pub(crate) const LONGEST_RATE_LIMIT: Duration = Duration::from_secs(120);
/// For a provider that doesn't say how long.
const RATE_LIMIT_WAIT: Duration = Duration::from_secs(30);
const BLOCKED_WAIT: Duration = Duration::from_millis(1_500);

impl Cause {
    /// The wait before the next try after `tried` of them, the last of which failed for
    /// `before`. `None`: no more tries. There are never more than [`RECOVERY_DELAYS`].
    pub(crate) fn wait(self, tried: usize, before: Option<Cause>) -> Option<Duration> {
        let usual = RECOVERY_DELAYS.get(tried).copied()?;
        let within = |max: usize| (tried < max).then_some(usual);
        match self {
            Self::NoInternet | Self::Network | Self::Unknown => Some(usual),
            // Every try looks up a new link. If two are refused, a third will be too.
            Self::Refused | Self::Internal => within(2),
            Self::RateLimited { after } => (tried < 2)
                .then(|| after.unwrap_or(RATE_LIMIT_WAIT))
                .filter(|w| *w <= LONGEST_RATE_LIMIT),
            // Often gone a moment later. If not, asking again only makes it worse.
            Self::Blocked { after } => (after.is_none()
                && !matches!(before, Some(Self::Blocked { .. })))
            .then_some(BLOCKED_WAIT),
            Self::Unreadable | Self::Gone => None,
        }
    }

    /// How many tries there are in all.
    pub(crate) fn tries(self) -> usize {
        match self {
            Self::NoInternet | Self::Network | Self::Unknown => RECOVERY_DELAYS.len(),
            Self::Refused | Self::Internal | Self::RateLimited { .. } => 2,
            Self::Blocked { .. } | Self::Unreadable => 1,
            Self::Gone => 0,
        }
    }

    /// Its stable name in a report.
    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::NoInternet => "no_internet",
            Self::Network => "network",
            Self::Refused => "refused",
            Self::RateLimited { .. } => "rate_limited",
            Self::Blocked { .. } => "blocked",
            Self::Unreadable => "unreadable",
            Self::Gone => "gone",
            Self::Internal => "internal",
            Self::Unknown => "unknown",
        }
    }

    pub(crate) fn of(e: &Error) -> Self {
        match e {
            Error::Offline | Error::Network { .. } => Self::Network,
            Error::RateLimited { retry_after_ms } => Self::RateLimited {
                after: retry_after_ms.map(Duration::from_millis),
            },
            Error::BlockedByProvider { retry_after_ms } => Self::Blocked {
                after: retry_after_ms.map(Duration::from_millis),
            },
            Error::Io { .. } | Error::Internal { .. } => Self::Internal,
            _ => Self::Gone,
        }
    }
}

/// What is known about one failure.
#[derive(Debug, Clone)]
pub(crate) struct Failure {
    pub(crate) cause: Cause,
    /// What the listener is told if it stays that way.
    pub(crate) error: Error,
    pub(crate) http_status: Option<u16>,
    pub(crate) detail: String,
}

impl Failure {
    pub(crate) fn offline() -> Self {
        Self {
            cause: Cause::NoInternet,
            error: Error::Offline,
            http_status: None,
            detail: "no network".into(),
        }
    }

    /// A lookup failed.
    pub(crate) fn lookup(e: &Error) -> Self {
        Self {
            cause: Cause::of(e),
            error: e.clone(),
            http_status: None,
            detail: e.to_string(),
        }
    }

    /// The player gave up. It only sees its connection to the app close, so what broke the
    /// stream behind it, if that is known, says more.
    pub(crate) fn player(
        kind: PlayerErrorKind,
        message: &str,
        stream: Option<&CacheError>,
    ) -> Self {
        if let Some(e) = stream {
            let error = cache_error(e);
            let cause = match e {
                CacheError::Denied | CacheError::Fetch(FetchError::Expired) => Cause::Refused,
                _ => Cause::of(&error),
            };
            return Self {
                cause,
                error,
                http_status: http_status(e),
                detail: format!("{message} (stream: {e})"),
            };
        }
        Self {
            cause: match kind {
                PlayerErrorKind::Forbidden => Cause::Refused,
                PlayerErrorKind::Network => Cause::Network,
                PlayerErrorKind::Decode => Cause::Unreadable,
                PlayerErrorKind::Other => Cause::Unknown,
            },
            error: player_error(kind, message.to_owned()),
            http_status: None,
            detail: message.to_owned(),
        }
    }
}

fn http_status(e: &CacheError) -> Option<u16> {
    match e {
        CacheError::Fetch(FetchError::RateLimited { .. }) => Some(429),
        CacheError::Fetch(FetchError::Denied(s)) => Some(*s).filter(|s| *s > 0),
        CacheError::Fetch(FetchError::Network(m) | FetchError::Protocol(m)) => {
            m.strip_prefix("HTTP ")?.parse().ok()
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn waits(c: Cause) -> Vec<u64> {
        let mut out = vec![];
        let mut before = None;
        while let Some(w) = c.wait(out.len(), before) {
            out.push(w.as_millis() as u64);
            before = Some(c);
        }
        assert!(out.len() <= RECOVERY_DELAYS.len());
        assert_eq!(
            out.len(),
            if c == Cause::Unreadable { 0 } else { c.tries() },
            "{c:?}"
        );
        out
    }

    #[test]
    fn each_cause_has_its_own_answer() {
        let limit = |s| Cause::RateLimited {
            after: Some(Duration::from_secs(s)),
        };
        assert_eq!(waits(Cause::Network), [250, 2_000, 5_000, 10_000]);
        assert_eq!(waits(Cause::Refused), [250, 2_000]);
        assert_eq!(waits(Cause::Blocked { after: None }), [1_500]);
        let refused = Cause::Blocked {
            after: Some(Duration::from_secs(120)),
        };
        assert_eq!(refused.wait(0, None), None);
        assert!(waits(Cause::Gone).is_empty());
        assert!(waits(Cause::Unreadable).is_empty());
        assert_eq!(waits(limit(40)), [40_000, 40_000]);
        assert_eq!(limit(600).wait(0, None), None, "saying so beats waiting");
    }

    #[test]
    fn what_broke_the_stream_says_more_than_the_player() {
        let f = |e: &CacheError| Failure::player(PlayerErrorKind::Other, "Failed to open", Some(e));
        let limited = f(&CacheError::Fetch(FetchError::RateLimited {
            retry_after: Some(Duration::from_secs(9)),
        }));
        assert!(matches!(
            limited.error,
            Error::RateLimited {
                retry_after_ms: Some(9_000)
            }
        ));
        assert_eq!(limited.http_status, Some(429));
        assert_eq!(f(&CacheError::Denied).cause, Cause::Refused);
        let down = f(&CacheError::Fetch(FetchError::Network("HTTP 503".into())));
        assert_eq!((down.cause, down.http_status), (Cause::Network, Some(503)));
    }
}
