//! Headphone tuning (`tuning` and `tuningChoices` in the UI contract). The work is in
//! `music-tuning`; this connects it to the engine's player, library and settings.

use std::sync::OnceLock;

use music_core::FilterSegment;
use music_engine::{Engine, runtime};
use music_tuning::client::{Client, Error as ClientError};
use music_tuning::db::{Form, Model};
use music_tuning::listen::{Answer, Focus};
use music_tuning::profiles::{Basis, Mode, Profiles, Saved};
use music_tuning::service::{Error, Host, Output, Service, Side, TestResult, View};
use music_tuning::{TuningFilter, refs::Suggestion};
use tokio::sync::watch;

use super::dto::BridgeError;
use super::engine::engine;
use super::info::online_info_enabled;
use crate::frb_generated::StreamSink;

const PROFILES_KEY: &str = "tuning.profiles";
const SEARCH_LIMIT: usize = 50;

#[derive(Debug, Clone, Copy)]
pub enum TuningModeDto {
    Normal,
    NoiseCancelling,
    Transparency,
}

#[derive(Debug, Clone, Copy)]
pub enum TuningFocusDto {
    Bass,
    Voices,
    Treble,
    Warmth,
    FinalCheck,
}

#[derive(Debug, Clone, Copy)]
pub enum TuningAnswerDto {
    A,
    B,
    Same,
}

#[derive(Debug, Clone, Copy)]
pub enum HeadphoneFormDto {
    InEar,
    Earbud,
    OverEar,
}

#[derive(Debug, Clone)]
pub struct SavedTuningDto {
    /// From the listening test, not from measurements.
    pub estimate: bool,
    pub device: Option<String>,
    pub target: Option<String>,
    /// Who measured the headphones, for the credit line.
    pub sources: Vec<String>,
    pub before_db: Option<f64>,
    pub after_db: Option<f64>,
    pub bass_limited: bool,
}

#[derive(Debug, Clone)]
pub struct TuningTestDto {
    pub round: u32,
    pub rounds: u32,
    pub focus: TuningFocusDto,
    pub side_b: bool,
}

#[derive(Debug, Clone)]
pub struct TuningDto {
    pub mode: TuningModeDto,
    pub enabled: bool,
    pub comparing: bool,
    pub current: Option<SavedTuningDto>,
    pub saved_modes: Vec<TuningModeDto>,
    pub test: Option<TuningTestDto>,
    /// The last test's tuning was applied (`true`) or the original won (`false`).
    pub last_test_applied: Option<bool>,
}

#[derive(Debug, Clone)]
pub struct HeadphoneDto {
    pub name: String,
    pub form: HeadphoneFormDto,
    pub source: String,
}

#[derive(Debug, Clone)]
pub struct HeadphoneSuggestionDto {
    pub name: String,
    pub before_db: Option<f64>,
    pub after_db: Option<f64>,
    pub bass_limited: bool,
}

impl From<Mode> for TuningModeDto {
    fn from(m: Mode) -> Self {
        match m {
            Mode::Normal => Self::Normal,
            Mode::NoiseCancelling => Self::NoiseCancelling,
            Mode::Transparency => Self::Transparency,
        }
    }
}

impl From<&Saved> for SavedTuningDto {
    fn from(s: &Saved) -> Self {
        let (estimate, device, sources) = match &s.basis {
            Basis::Measured { device, sources } => (false, Some(device.clone()), sources.clone()),
            Basis::Estimate => (true, None, Vec::new()),
        };
        Self {
            estimate,
            device,
            target: s.target.clone(),
            sources,
            before_db: s.quality.map(|q| q.before_db),
            after_db: s.quality.map(|q| q.after_db),
            bass_limited: s.quality.is_some_and(|q| q.bass_limited),
        }
    }
}

impl From<View> for TuningDto {
    fn from(v: View) -> Self {
        Self {
            mode: v.profile.mode.into(),
            enabled: v.profile.enabled,
            comparing: v.comparing,
            current: v.profile.current().map(Into::into),
            saved_modes: v.profile.saved.keys().map(|m| (*m).into()).collect(),
            test: v.test.map(|t| TuningTestDto {
                round: t.round as u32,
                rounds: t.rounds as u32,
                focus: match t.focus {
                    Focus::Bass => TuningFocusDto::Bass,
                    Focus::Voices => TuningFocusDto::Voices,
                    Focus::Treble => TuningFocusDto::Treble,
                    Focus::Warmth => TuningFocusDto::Warmth,
                    Focus::Final => TuningFocusDto::FinalCheck,
                },
                side_b: t.side == Side::B,
            }),
            last_test_applied: v.last_test.map(|r| r == TestResult::Applied),
        }
    }
}

impl From<Model> for HeadphoneDto {
    fn from(m: Model) -> Self {
        Self {
            form: match m.form() {
                Form::InEar => HeadphoneFormDto::InEar,
                Form::Earbud => HeadphoneFormDto::Earbud,
                Form::OverEar => HeadphoneFormDto::OverEar,
            },
            source: m.source().to_owned(),
            name: m.name,
        }
    }
}

impl From<Suggestion> for HeadphoneSuggestionDto {
    fn from(s: Suggestion) -> Self {
        Self {
            name: s.model,
            before_db: Some(s.expected.before_db),
            after_db: Some(s.expected.after_db),
            bass_limited: s.expected.bass_limited,
        }
    }
}

impl From<Error> for BridgeError {
    fn from(e: Error) -> Self {
        let kind = match &e {
            Error::Client(ClientError::Network(_)) => "network",
            Error::Client(ClientError::OnlineOff) => "offline",
            Error::Client(ClientError::Unexpected) => "unavailable",
            Error::UnknownModel(_) => "not_found",
            Error::NeedsTest | Error::NoTest | Error::NoOutput => "invalid",
            Error::Superseded => "cancelled",
        };
        Self {
            kind: kind.into(),
            message: e.to_string(),
            retryable: matches!(kind, "network" | "unavailable"),
        }
    }
}

struct AppHost {
    engine: Engine,
    changed: watch::Sender<u64>,
}

impl Host for AppHost {
    fn play_through(&self, filters: Vec<FilterSegment>) {
        if let Err(e) = self.engine.set_filters(&[&TuningFilter(filters)]) {
            tracing::error!("tuning not applied: {e}");
        }
    }
    fn save(&self, profiles: &Profiles) {
        if let Err(e) = self.engine.library().set_setting(PROFILES_KEY, profiles) {
            tracing::error!("tuning not saved: {e}");
        }
    }
    fn changed(&self) {
        self.changed.send_modify(|n| *n += 1);
    }
}

struct Tuning {
    service: Service<AppHost>,
    changed: watch::Receiver<u64>,
}

fn tuning() -> Result<&'static Tuning, BridgeError> {
    static T: OnceLock<Tuning> = OnceLock::new();
    if let Some(t) = T.get() {
        return Ok(t);
    }
    let engine = engine()?.clone();
    // Unreadable settings must not keep the app from playing: start with none.
    let profiles = engine
        .library()
        .setting(PROFILES_KEY)
        .unwrap_or_else(|e| {
            tracing::warn!("saved tunings not read: {e}");
            None
        })
        .unwrap_or_default();
    let client = Client::new(engine.env().cache_dir.join("tuning")).map_err(Error::from)?;
    let (tx, rx) = watch::channel(0);
    let host = AppHost {
        engine,
        changed: tx,
    };
    Ok(T.get_or_init(|| Tuning {
        service: Service::new(client, host, profiles),
        changed: rx,
    }))
}

/// Runs a lookup on the engine's runtime (FRB's async executor is not tokio).
async fn run<T, Fut>(
    f: impl FnOnce(&'static Service<AppHost>, bool) -> Fut,
) -> Result<T, BridgeError>
where
    T: Send + 'static,
    Fut: std::future::Future<Output = Result<T, Error>> + Send + 'static,
{
    let work = f(&tuning()?.service, online_info_enabled()?);
    runtime::spawn(work)
        .await
        .map_err(|e| BridgeError {
            kind: "internal".into(),
            message: e.to_string(),
            retryable: false,
        })?
        .map_err(Into::into)
}

/// The tuning now and after every change. A new listener means a new player (the app's
/// screens can restart while the engine lives on), so the filters are sent again. If
/// the engine isn't started the stream just closes.
pub fn tuning_events(sink: StreamSink<TuningDto>) {
    let Ok(t) = tuning() else { return };
    let mut rx = t.changed.clone();
    t.service.resend();
    runtime::spawn(async move {
        loop {
            if sink.add(t.service.view().into()).is_err() || rx.changed().await.is_err() {
                break;
            }
        }
    });
}

/// The shell reports where sound comes out, at start and after every change. The
/// output's own tuning is applied.
#[flutter_rust_bridge::frb(sync)]
pub fn tuning_set_output(id: String, name: String, kind: String) -> Result<(), BridgeError> {
    tuning()?.service.set_output(Output { id, name, kind });
    Ok(())
}

pub async fn tuning_search(query: String) -> Result<Vec<HeadphoneDto>, BridgeError> {
    let found = run(|s, online| async move { s.search(&query, SEARCH_LIMIT, online).await }).await;
    Ok(found?.into_iter().map(Into::into).collect())
}

/// Which measured models the current output probably is, from its name.
pub async fn tuning_guess() -> Result<Vec<HeadphoneDto>, BridgeError> {
    let found = run(|s, online| async move { s.guess(online).await }).await;
    Ok(found?.into_iter().map(Into::into).collect())
}

/// Headphones worth imitating: ranked for a measured `device`, otherwise a plain list
/// for its `form`.
pub async fn tuning_suggest(
    device: Option<String>,
    form: HeadphoneFormDto,
) -> Result<Vec<HeadphoneSuggestionDto>, BridgeError> {
    if let Some(device) = device {
        let found = run(|s, online| async move { s.suggest(&device, online).await }).await;
        return Ok(found?.into_iter().map(Into::into).collect());
    }
    let form = match form {
        HeadphoneFormDto::InEar => Form::InEar,
        HeadphoneFormDto::Earbud => Form::Earbud,
        HeadphoneFormDto::OverEar => Form::OverEar,
    };
    let names = run(|s, online| async move { s.references(form, online).await }).await;
    Ok(names?
        .into_iter()
        .map(|name| HeadphoneSuggestionDto {
            name,
            before_db: None,
            after_db: None,
            bass_limited: false,
        })
        .collect())
}

/// Tunes the current output and mode. No `target` means neutral (or the plain
/// listening-test result); no `device` means it isn't in the database.
pub async fn tuning_apply(
    device: Option<String>,
    target: Option<String>,
) -> Result<(), BridgeError> {
    run(|s, online| async move {
        s.imitate(device.as_deref(), target.as_deref(), online)
            .await
            .map(|_| ())
    })
    .await
}

#[flutter_rust_bridge::frb(sync)]
pub fn tuning_set_enabled(on: bool) -> Result<(), BridgeError> {
    Ok(tuning()?.service.set_enabled(on)?)
}

#[flutter_rust_bridge::frb(sync)]
pub fn tuning_set_mode(mode: TuningModeDto) -> Result<(), BridgeError> {
    Ok(tuning()?.service.set_mode(match mode {
        TuningModeDto::Normal => Mode::Normal,
        TuningModeDto::NoiseCancelling => Mode::NoiseCancelling,
        TuningModeDto::Transparency => Mode::Transparency,
    })?)
}

/// Plays the original sound, as loud as the tuned one, until called with `false`.
#[flutter_rust_bridge::frb(sync)]
pub fn tuning_compare(original: bool) -> Result<(), BridgeError> {
    Ok(tuning()?.service.compare(original)?)
}

#[flutter_rust_bridge::frb(sync)]
pub fn tuning_remove() -> Result<(), BridgeError> {
    Ok(tuning()?.service.remove()?)
}

#[flutter_rust_bridge::frb(sync)]
pub fn tuning_test_start() -> Result<(), BridgeError> {
    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos() as u64);
    Ok(tuning()?.service.start_test(seed)?)
}

#[flutter_rust_bridge::frb(sync)]
pub fn tuning_test_play(side_b: bool) -> Result<(), BridgeError> {
    let side = if side_b { Side::B } else { Side::A };
    Ok(tuning()?.service.play_side(side)?)
}

#[flutter_rust_bridge::frb(sync)]
pub fn tuning_test_answer(answer: TuningAnswerDto) -> Result<(), BridgeError> {
    Ok(tuning()?.service.answer(match answer {
        TuningAnswerDto::A => Answer::A,
        TuningAnswerDto::B => Answer::B,
        TuningAnswerDto::Same => Answer::Same,
    })?)
}

#[flutter_rust_bridge::frb(sync)]
pub fn tuning_test_undo() -> Result<(), BridgeError> {
    Ok(tuning()?.service.undo_answer()?)
}

#[flutter_rust_bridge::frb(sync)]
pub fn tuning_test_cancel() -> Result<(), BridgeError> {
    Ok(tuning()?.service.cancel_test()?)
}
