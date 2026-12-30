//! # resolver-guard
//!
//! YouTube refuses some networks: every lookup from there is answered with "confirm you're
//! not a bot". Asking again for each song doesn't help and may prolong it.
//!
//! [`Guard`] wraps a resolver and
//! - stops asking once the network was refused twice in a row, and asks again after
//!   [`WAITS`], when the network changes or when the listener presses Retry;
//! - if the listener allowed it, looks the song up and fetches it over mobile data
//!   meanwhile, through [`MobileData`]. Only for listening, never for saving songs.
//!
//! It asks when there is a song to play and never by itself.

#![cfg_attr(test, allow(clippy::unwrap_used))]

use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use async_trait::async_trait;
use music_core::{
    AudioPreference, Error, FetchStrategy, NetworkHint, ResolvedStream, Result, StreamResolver,
    TrackId,
};
use tokio::sync::watch;

const MINUTE: Duration = Duration::from_secs(60);

/// How long a network that was refused is left alone, longer each time. Short at first: a
/// refusal has been seen to clear by itself within minutes.
pub const WAITS: [Duration; 4] = [
    Duration::from_secs(2 * 60),
    Duration::from_secs(5 * 60),
    Duration::from_secs(15 * 60),
    Duration::from_secs(30 * 60),
];
/// Two refusals within this time count as one after the other. A single one often clears.
const STREAK: Duration = MINUTE;
/// How long mobile data is left alone after it couldn't be used.
const MOBILE_PAUSE: Duration = MINUTE;

/// The phone's mobile data, while something else is the network in use.
#[async_trait]
pub trait MobileData: Send + Sync + 'static {
    async fn resolve(&self, track: &TrackId, pref: &AudioPreference) -> Result<ResolvedStream>;
    /// Bytes `start..=end` of a stream found by [`Self::resolve`].
    async fn fetch(&self, stream: &ResolvedStream, start: u64, end: u64) -> Result<Vec<u8>>;
}

/// For the screens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Status {
    /// This network was refused; it is asked again from this time on (unix ms).
    pub ask_again_at: Option<u64>,
    /// The last song came over mobile data because of that.
    pub over_mobile: bool,
}

#[derive(Default)]
struct State {
    /// Counts networks, so an answer from the one before isn't held against this one.
    network: u64,
    /// This network is Wi-Fi or a cable and nothing else, see [`carries_alone`].
    fixed: bool,
    refused_at: Option<u64>,
    /// Which of [`WAITS`] comes next.
    refusals: usize,
    until: Option<u64>,
    /// The listener pressed Retry: the next lookup asks in any case.
    ask_now: bool,
    mobile_allowed: bool,
    mobile_pause: Option<u64>,
}

impl State {
    fn wait_left(&self, now: u64) -> Option<u64> {
        // More than the longest wait means the clock was set back.
        left(self.until, now, WAITS[WAITS.len() - 1])
    }

    /// Counts a refusal. The wait, unless it was the first one.
    fn refused(&mut self, now: u64) -> Option<u64> {
        if let Some(left) = self.wait_left(now) {
            return Some(left);
        }
        let again = self
            .refused_at
            .replace(now)
            .is_some_and(|at| now.abs_diff(at) <= ms(STREAK));
        if !again && self.refusals == 0 {
            return None;
        }
        let wait = ms(WAITS[self.refusals.min(WAITS.len() - 1)]);
        self.refusals += 1;
        self.until = Some(now + wait);
        Some(wait)
    }

    fn forget_refusals(&mut self) {
        self.refused_at = None;
        self.refusals = 0;
        self.until = None;
    }
}

fn left(until: Option<u64>, now: u64, longest: Duration) -> Option<u64> {
    until
        .and_then(|u| u.checked_sub(now))
        .filter(|l| (1..=ms(longest)).contains(l))
}

fn ms(d: Duration) -> u64 {
    d.as_millis() as u64
}

/// The wall clock: it also runs while the phone sleeps.
fn unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// Whether mobile data would be another way out. Not on mobile data already, and not with
/// a VPN: the listener wants everything to go through that.
fn carries_alone(kind: &str) -> bool {
    matches!(kind, "Wi-Fi" | "cable")
}

struct Shared {
    state: Mutex<State>,
    status: watch::Sender<Status>,
    now: Box<dyn Fn() -> u64 + Send + Sync>,
}

/// The listener's choice and what the screens show. Cheap to clone.
#[derive(Clone)]
pub struct Control(Arc<Shared>);

impl Default for Control {
    fn default() -> Self {
        Self::with_clock(unix_ms)
    }
}

impl Control {
    pub fn with_clock(now: impl Fn() -> u64 + Send + Sync + 'static) -> Self {
        Self(Arc::new(Shared {
            state: Mutex::default(),
            status: watch::Sender::default(),
            now: Box::new(now),
        }))
    }

    /// May songs come over mobile data while Wi-Fi is refused? Off until this is called.
    pub fn allow_mobile(&self, on: bool) {
        self.state().mobile_allowed = on;
        if !on {
            self.say(|s| s.over_mobile = false);
        }
    }
    pub fn mobile_allowed(&self) -> bool {
        self.state().mobile_allowed
    }
    pub fn status(&self) -> watch::Receiver<Status> {
        self.0.status.subscribe()
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.0.state.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn now(&self) -> u64 {
        (self.0.now)()
    }
    fn say(&self, change: impl FnOnce(&mut Status)) {
        self.0.status.send_if_modified(|s| {
            let before = *s;
            change(s);
            *s != before
        });
    }

    fn mobile_ready(&self) -> bool {
        let now = self.now();
        let s = self.state();
        s.mobile_allowed && s.fixed && left(s.mobile_pause, now, MOBILE_PAUSE).is_none()
    }

    fn hint(&self, hint: NetworkHint<'_>) {
        match hint {
            NetworkHint::Changed { kind } => {
                {
                    let mut s = self.state();
                    s.network += 1;
                    s.fixed = carries_alone(kind);
                    s.mobile_pause = None;
                    s.forget_refusals();
                }
                self.say(|s| *s = Status::default());
            }
            NetworkHint::AskAgain => {
                let mut s = self.state();
                s.ask_now = true;
                s.mobile_pause = None;
            }
        }
    }
}

pub struct Guard {
    inner: Arc<dyn StreamResolver>,
    mobile: Option<Arc<dyn MobileData>>,
    control: Control,
}

impl Guard {
    pub fn new(
        inner: Arc<dyn StreamResolver>,
        mobile: Option<Arc<dyn MobileData>>,
        control: Control,
    ) -> Self {
        Self {
            inner,
            mobile,
            control,
        }
    }

    /// Asks over the network in use, unless it has to wait.
    async fn ask(&self, track: &TrackId, pref: &AudioPreference) -> Result<ResolvedStream> {
        let c = &self.control;
        let network = {
            let now = c.now();
            let mut s = c.state();
            let ask_now = std::mem::take(&mut s.ask_now);
            if let Some(left) = s.wait_left(now)
                && !ask_now
            {
                return Err(refused(Some(left)));
            }
            s.network
        };
        let answer = self.inner.resolve(track, pref).await;
        let now = c.now();
        let mut s = c.state();
        if s.network != network {
            // That was another network's answer.
            return answer;
        }
        match &answer {
            Err(Error::BlockedByProvider { .. }) => {
                let wait = s.refused(now);
                drop(s);
                if let Some(w) = wait {
                    tracing::info!(minutes = w / 60_000, "this network is refused; waiting");
                    c.say(|st| st.ask_again_at = Some(now + w));
                }
                Err(refused(wait))
            }
            Ok(_) => {
                s.forget_refusals();
                drop(s);
                c.say(|st| *st = Status::default());
                answer
            }
            Err(_) => answer,
        }
    }

    /// `None`: mobile data is no help.
    async fn ask_mobile(
        &self,
        track: &TrackId,
        pref: &AudioPreference,
    ) -> Option<Result<ResolvedStream>> {
        let mobile = self.mobile.as_ref()?;
        if !pref.listening || !self.control.mobile_ready() {
            return None;
        }
        let mut pref = pref.clone();
        pref.max_bitrate_kbps = match (pref.max_bitrate_kbps, pref.mobile_max_kbps) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        match mobile.resolve(track, &pref).await {
            Ok(mut stream) => {
                // Without a length it can't be fetched in pieces.
                stream.content_length?;
                let (FetchStrategy::RangeHeader { chunk_bytes }
                | FetchStrategy::RangeQuery { chunk_bytes }
                | FetchStrategy::Resolver { chunk_bytes }) = stream.fetch
                else {
                    return None;
                };
                stream.fetch = FetchStrategy::Resolver { chunk_bytes };
                self.control.say(|s| s.over_mobile = true);
                Some(Ok(stream))
            }
            // The song itself is the problem, wherever it is asked for.
            Err(e @ (Error::Unavailable { .. } | Error::NotFound { .. })) => Some(Err(e)),
            Err(e) => {
                tracing::info!(error = %e, "mobile data didn't help");
                let until = self.control.now() + ms(MOBILE_PAUSE);
                self.control.state().mobile_pause = Some(until);
                self.control.say(|s| s.over_mobile = false);
                None
            }
        }
    }
}

fn refused(retry_after_ms: Option<u64>) -> Error {
    Error::BlockedByProvider { retry_after_ms }
}

#[async_trait]
impl StreamResolver for Guard {
    fn id(&self) -> &str {
        self.inner.id()
    }
    fn priority(&self) -> i32 {
        self.inner.priority()
    }
    fn handles(&self, track: &TrackId) -> bool {
        self.inner.handles(track)
    }

    async fn resolve(&self, track: &TrackId, pref: &AudioPreference) -> Result<ResolvedStream> {
        match self.ask(track, pref).await {
            Err(e @ Error::BlockedByProvider { .. }) => {
                self.ask_mobile(track, pref).await.unwrap_or(Err(e))
            }
            answer => answer,
        }
    }

    async fn fetch(&self, stream: &ResolvedStream, start: u64, end: u64) -> Result<Vec<u8>> {
        // The listener can take the permission back, or turn on a VPN, during a song. It is
        // then looked up again.
        let allowed = {
            let s = self.control.state();
            s.mobile_allowed && s.fixed
        };
        match &self.mobile {
            Some(m) if allowed => m.fetch(stream, start, end).await,
            _ => Err(refused(None)),
        }
    }

    fn hint(&self, hint: NetworkHint<'_>) {
        self.control.hint(hint);
        self.inner.hint(hint);
    }

    async fn warm_up(&self) -> Result<()> {
        self.inner.warm_up().await
    }
    fn version(&self) -> Option<String> {
        self.inner.version()
    }
    async fn update(&self) -> Result<Option<String>> {
        self.inner.update().await
    }
}

#[cfg(test)]
mod tests;
