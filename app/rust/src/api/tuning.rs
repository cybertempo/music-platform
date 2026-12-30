//! Headphone tuning (`tuning` and `tuningChoices` in the UI contract). The work is in
//! `music-tuning`; this connects it to the engine's player, library and settings.

use std::sync::{Arc, OnceLock};

use music_core::{Feature, FilterSegment};
use music_engine::{Engine, runtime};
use music_tuning::client::{Client, Error as ClientError};
use music_tuning::db::{Form, Model};
use music_tuning::hearing::{self, HearingCheck, Problem};
use music_tuning::listen::{Answer, Focus};
use music_tuning::profiles::{Basis, Mode, Profiles, Saved, Target};
use music_tuning::safety::{Listening, Warning};
use music_tuning::service::{CheckResult, Error, Host, Output, Service, Side, TestResult, View};
use music_tuning::{TuningFilter, refs::Suggestion};
use tokio::sync::watch;

use super::dto::BridgeError;
use super::engine::engine;
use super::info::online_info_enabled;
use crate::frb_generated::StreamSink;

const PROFILES_KEY: &str = "tuning.profiles";
const LISTENING_KEY: &str = "tuning.listening";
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
    /// The headphone it imitates; `None` for neutral or the listener's own sound.
    pub target: Option<String>,
    /// Aims for the listener's own sound, from the listening test.
    pub mine: bool,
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

#[derive(Debug, Clone, Copy)]
pub enum HearingProblemDto {
    TooLoud,
    TooQuiet,
    Guessing,
}

#[derive(Debug, Clone)]
pub struct HearingDto {
    pub saved: bool,
    pub enabled: bool,
    /// Pitches done while a check runs; `None` when none does.
    pub step: Option<u32>,
    pub steps: u32,
    /// Which beep of this pitch is asked about, from 1; 0 when none is.
    pub beep: u32,
    /// How far the check is, from 0 to 1. Every answer moves it.
    pub progress: f64,
    /// The listener is still setting the phone's volume, before the first question.
    pub setting_volume: bool,
    /// It has to be set again because it changed during the check.
    pub volume_changed: bool,
    pub right_ear: bool,
    /// How the last check ended: whether it changes the sound, or what went wrong.
    pub last_helps: Option<bool>,
    pub large_difference: bool,
    pub problem: Option<HearingProblemDto>,
}

#[derive(Debug, Clone, Copy)]
pub enum LoudnessWarningDto {
    TooLoud,
    WeekUsedUp,
}

#[derive(Debug, Clone)]
pub struct LoudnessDto {
    pub on: bool,
    pub limit_db: f64,
    /// An estimate; `None` when nothing plays into the listener's ears.
    pub level_db: Option<f64>,
    /// Part of a week's safe listening used in the last seven days.
    pub week_share: f64,
    pub warning: Option<LoudnessWarningDto>,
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
    /// The listener's own sound is known and can go on any measured device.
    pub has_taste: bool,
    /// The listener marked this output as a speaker.
    pub speaker: bool,
    pub hearing: HearingDto,
    pub loudness: LoudnessDto,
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
            target: match &s.target {
                Target::Model(m) => Some(m.clone()),
                Target::Neutral | Target::Mine => None,
            },
            mine: s.target == Target::Mine,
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
            has_taste: v.listener.taste.is_some(),
            speaker: v.profile.speaker,
            hearing: HearingDto {
                saved: v.listener.hearing.is_some(),
                enabled: v.listener.hearing_on,
                step: v.check.map(|c| c.step as u32),
                steps: HearingCheck::STEPS as u32,
                beep: v.check.map_or(0, |c| c.number as u32),
                progress: v.check.map_or(0.0, |c| c.progress),
                setting_volume: v.check.is_some_and(|c| c.setting_volume),
                volume_changed: v.check.is_some_and(|c| c.volume_changed),
                right_ear: v
                    .check
                    .is_some_and(|c| c.beep.ear == Some(hearing::Ear::Right)),
                last_helps: match v.last_check {
                    Some(CheckResult::Done { helps, .. }) => Some(helps),
                    _ => None,
                },
                large_difference: matches!(
                    v.last_check,
                    Some(CheckResult::Done {
                        large_difference: true,
                        ..
                    })
                ),
                problem: match v.last_check {
                    Some(CheckResult::Failed(p)) => Some(match p {
                        Problem::TooLoud => HearingProblemDto::TooLoud,
                        Problem::TooQuiet => HearingProblemDto::TooQuiet,
                        Problem::Guessing => HearingProblemDto::Guessing,
                    }),
                    _ => None,
                },
            },
            loudness: LoudnessDto {
                on: v.safety.on,
                limit_db: v.safety.limit_db,
                level_db: v.safety.level_db,
                week_share: v.safety.week_share,
                warning: v.safety.warning.map(|w| match w {
                    Warning::TooLoud => LoudnessWarningDto::TooLoud,
                    Warning::WeekUsedUp => LoudnessWarningDto::WeekUsedUp,
                }),
            },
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
            Error::NeedsTest
            | Error::NoTest
            | Error::NoOutput
            | Error::NoTaste
            | Error::NeedsHeadphones => "invalid",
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
        if let Err(e) = self.engine.set_filter(Arc::new(TuningFilter(filters))) {
            tracing::error!("tuning not applied: {e}");
        }
    }
    fn save(&self, profiles: &Profiles) {
        // Off: the saved tunings were never loaded, so don't replace them.
        if !self.engine.has(Feature::HeadphoneTuning) {
            return;
        }
        if let Err(e) = self.engine.library().set_setting(PROFILES_KEY, profiles) {
            tracing::error!("tuning not saved: {e}");
        }
    }
    fn save_listening(&self, listening: &Listening) {
        if let Err(e) = self.engine.library().set_setting(LISTENING_KEY, listening) {
            tracing::error!("listening time not saved: {e}");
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
    // Off: nothing changes the sound. The service still runs for loudness warnings.
    let profiles = if engine.has(Feature::HeadphoneTuning) {
        saved(&engine, PROFILES_KEY)
    } else {
        Profiles::default()
    };
    let listening: Listening = saved(&engine, LISTENING_KEY);
    let client = Client::new(engine.env().cache_dir.join("tuning")).map_err(Error::from)?;
    let (tx, rx) = watch::channel(0);
    let host = AppHost {
        engine,
        changed: tx,
    };
    Ok(T.get_or_init(|| Tuning {
        service: Service::new(client, host, profiles, listening),
        changed: rx,
    }))
}

/// The service for one feature's commands: `unsupported` when that feature is off.
fn service_for(f: Feature) -> Result<&'static Service<AppHost>, BridgeError> {
    if !engine()?.has(f) {
        return Err(music_core::Error::unsupported(f.id()).into());
    }
    Ok(&tuning()?.service)
}

/// Unreadable settings must not keep the app from playing: start with none.
fn saved<T: Default + serde::de::DeserializeOwned>(engine: &Engine, key: &str) -> T {
    engine
        .library()
        .setting(key)
        .unwrap_or_else(|e| {
            tracing::warn!("{key} not read: {e}");
            None
        })
        .unwrap_or_default()
}

fn seed() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos() as u64)
}

/// Runs a lookup on the engine's runtime (FRB's async executor is not tokio).
async fn run<T, Fut>(
    f: impl FnOnce(&'static Service<AppHost>, bool) -> Fut,
) -> Result<T, BridgeError>
where
    T: Send + 'static,
    Fut: std::future::Future<Output = Result<T, Error>> + Send + 'static,
{
    let work = f(
        service_for(Feature::HeadphoneTuning)?,
        online_info_enabled()?,
    );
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
            let view = t.service.view();
            super::equalizer::hold(view.test.is_some());
            if sink.add(view.into()).is_err() || rx.changed().await.is_err() {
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

/// Tunes the current output and mode. `mine` aims for the listener's own sound; without
/// it, no `target` means neutral. No `device` means it isn't in the database.
pub async fn tuning_apply(
    device: Option<String>,
    target: Option<String>,
    mine: bool,
) -> Result<(), BridgeError> {
    let target = match target {
        _ if mine => Target::Mine,
        Some(model) => Target::Model(model),
        None => Target::Neutral,
    };
    run(|s, online| async move {
        s.imitate(device.as_deref(), &target, online)
            .await
            .map(|_| ())
    })
    .await
}

#[flutter_rust_bridge::frb(sync)]
pub fn tuning_set_enabled(on: bool) -> Result<(), BridgeError> {
    Ok(service_for(Feature::HeadphoneTuning)?.set_enabled(on)?)
}

#[flutter_rust_bridge::frb(sync)]
pub fn tuning_set_mode(mode: TuningModeDto) -> Result<(), BridgeError> {
    Ok(service_for(Feature::HeadphoneTuning)?.set_mode(match mode {
        TuningModeDto::Normal => Mode::Normal,
        TuningModeDto::NoiseCancelling => Mode::NoiseCancelling,
        TuningModeDto::Transparency => Mode::Transparency,
    })?)
}

/// Plays the original sound, as loud as the tuned one, until called with `false`.
#[flutter_rust_bridge::frb(sync)]
pub fn tuning_compare(original: bool) -> Result<(), BridgeError> {
    Ok(service_for(Feature::HeadphoneTuning)?.compare(original)?)
}

#[flutter_rust_bridge::frb(sync)]
pub fn tuning_remove() -> Result<(), BridgeError> {
    Ok(service_for(Feature::HeadphoneTuning)?.remove()?)
}

/// The output is a speaker: no hearing help and no loudness warnings.
#[flutter_rust_bridge::frb(sync)]
pub fn tuning_set_speaker(speaker: bool) -> Result<(), BridgeError> {
    Ok(service_for(Feature::HeadphoneTuning)?.set_speaker(speaker)?)
}

pub async fn tuning_test_start() -> Result<(), BridgeError> {
    run(|s, online| async move { s.start_test(seed(), online).await }).await
}

#[flutter_rust_bridge::frb(sync)]
pub fn tuning_test_play(side_b: bool) -> Result<(), BridgeError> {
    let side = if side_b { Side::B } else { Side::A };
    Ok(service_for(Feature::HeadphoneTuning)?.play_side(side)?)
}

/// Not sync: choosing the next question takes long enough to skip a frame.
pub fn tuning_test_answer(answer: TuningAnswerDto) -> Result<(), BridgeError> {
    Ok(service_for(Feature::HeadphoneTuning)?.answer(match answer {
        TuningAnswerDto::A => Answer::A,
        TuningAnswerDto::B => Answer::B,
        TuningAnswerDto::Same => Answer::Same,
    })?)
}

#[flutter_rust_bridge::frb(sync)]
pub fn tuning_test_undo() -> Result<(), BridgeError> {
    Ok(service_for(Feature::HeadphoneTuning)?.undo_answer()?)
}

#[flutter_rust_bridge::frb(sync)]
pub fn tuning_test_cancel() -> Result<(), BridgeError> {
    Ok(service_for(Feature::HeadphoneTuning)?.cancel_test()?)
}

// ---- hearing check -------------------------------------------------------------------

#[flutter_rust_bridge::frb(sync)]
pub fn hearing_start() -> Result<(), BridgeError> {
    Ok(service_for(Feature::HeadphoneTuning)?.start_check(seed())?)
}

/// The sound for the current question as a WAV file, or `None` when no check runs. It
/// must play without filters, at the phone's volume.
#[flutter_rust_bridge::frb(sync)]
pub fn hearing_beep() -> Result<Option<Vec<u8>>, BridgeError> {
    let check = service_for(Feature::HeadphoneTuning)?.view().check;
    Ok(check.map(|c| hearing::wav(&c.beep)))
}

#[flutter_rust_bridge::frb(sync)]
pub fn hearing_answer(heard: bool) -> Result<(), BridgeError> {
    Ok(service_for(Feature::HeadphoneTuning)?.answer_check(heard)?)
}

/// The phone's volume changed during the check: back to setting it.
#[flutter_rust_bridge::frb(sync)]
pub fn hearing_volume_changed() -> Result<(), BridgeError> {
    Ok(service_for(Feature::HeadphoneTuning)?.check_volume_changed(seed())?)
}

#[flutter_rust_bridge::frb(sync)]
pub fn hearing_cancel() -> Result<(), BridgeError> {
    Ok(service_for(Feature::HeadphoneTuning)?.cancel_check()?)
}

#[flutter_rust_bridge::frb(sync)]
pub fn hearing_set_enabled(on: bool) -> Result<(), BridgeError> {
    Ok(service_for(Feature::HeadphoneTuning)?.set_hearing_enabled(on)?)
}

#[flutter_rust_bridge::frb(sync)]
pub fn hearing_remove() -> Result<(), BridgeError> {
    Ok(service_for(Feature::HeadphoneTuning)?.remove_hearing()?)
}

// ---- loudness --------------------------------------------------------------------------

/// Music played for the last `secs` with the volume this far below full, or nothing
/// did (`None`). The shell reports it every few seconds.
#[flutter_rust_bridge::frb(sync)]
pub fn loudness_played(secs: f64, volume_db: Option<f64>) -> Result<(), BridgeError> {
    let service = service_for(Feature::LoudnessWarning)?;
    match volume_db {
        Some(db) => {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs() as i64);
            service.played(now, secs, db + super::equalizer::level_db());
        }
        None => service.stopped(),
    }
    Ok(())
}

#[flutter_rust_bridge::frb(sync)]
pub fn loudness_set_warnings(on: bool, limit_db: f64) -> Result<(), BridgeError> {
    service_for(Feature::LoudnessWarning)?.set_warnings(on, limit_db);
    Ok(())
}

#[flutter_rust_bridge::frb(sync)]
pub fn loudness_dismiss() -> Result<(), BridgeError> {
    service_for(Feature::LoudnessWarning)?.dismiss_warning();
    Ok(())
}
