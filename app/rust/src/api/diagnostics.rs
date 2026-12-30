//! What went wrong and what is being done about it, for the Diagnostics screens. The
//! wording is Dart's business; this passes on what was measured.

use std::path::Path;

use music_core::{Feature, HostEnv};
use music_diagnostics::{Category, Diagnostics, Outcome, Report, Step};
use music_engine::{Connection, Registry, Trouble, TroubleState, runtime};

use super::dto::BridgeError;
use super::engine::engine;
use crate::frb_generated::StreamSink;

/// A song that broke: what the app is doing, or that it gave up.
#[derive(Debug, Clone)]
pub struct TroubleDto {
    pub state: TroubleStateDto,
    /// The try under way or waited for, out of how many.
    pub attempt: u32,
    pub attempts: u32,
    /// When that is, in milliseconds since 1970. Once it failed: when the provider wants
    /// to be asked again, if it said so.
    pub next_at: Option<i64>,
    /// What broke it, named as in its report.
    pub code: String,
    pub error: BridgeError,
    pub source: String,
    pub incident: Option<i64>,
}

#[derive(Debug, Clone, Copy)]
pub enum TroubleStateDto {
    Reconnecting,
    WaitingForConnection,
    WaitingForProvider,
    Failed,
}

#[derive(Debug, Clone, Copy)]
pub enum IncidentCategoryDto {
    Playback,
    Recovered,
    Problem,
}

#[derive(Debug, Clone, Copy)]
pub enum IncidentOutcomeDto {
    Recovered,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone)]
pub struct IncidentStepDto {
    pub at: i64,
    pub component: String,
    pub text: String,
}

/// Facts nobody measured are null.
#[derive(Debug, Clone)]
pub struct IncidentDto {
    pub id: i64,
    pub at: i64,
    pub last_at: i64,
    pub count: u32,
    pub category: IncidentCategoryDto,
    pub component: String,
    pub code: String,
    pub message: String,
    pub source: Option<String>,
    pub connection: Option<String>,
    pub position_ms: Option<i64>,
    pub duration_ms: Option<i64>,
    pub outcome: Option<IncidentOutcomeDto>,
    pub ended_by: Option<String>,
    pub attempts: Option<u32>,
    pub elapsed_ms: Option<i64>,
    pub http_status: Option<u16>,
    pub position_kept: Option<bool>,
    pub timeline: Vec<IncidentStepDto>,
}

#[derive(Debug, Clone)]
pub struct DiagnosticsDto {
    /// Newest first.
    pub incidents: Vec<IncidentDto>,
    pub used_bytes: i64,
    pub limit_bytes: i64,
    /// Problems from before this are forgotten.
    pub cleared_at: i64,
}

/// What the app keeps on this device, in bytes.
#[derive(Debug, Clone, Copy)]
pub struct StorageDto {
    pub cache: i64,
    /// The library, settings and reports.
    pub app_data: i64,
    pub saved_music: i64,
}

fn int(v: u64) -> i64 {
    i64::try_from(v).unwrap_or(i64::MAX)
}

impl From<Trouble> for TroubleDto {
    fn from(t: Trouble) -> Self {
        Self {
            state: match t.state {
                TroubleState::Reconnecting => TroubleStateDto::Reconnecting,
                TroubleState::WaitingForConnection => TroubleStateDto::WaitingForConnection,
                TroubleState::WaitingForProvider => TroubleStateDto::WaitingForProvider,
                TroubleState::Failed => TroubleStateDto::Failed,
            },
            attempt: t.attempt,
            attempts: t.attempts,
            next_at: t.next_at.map(int),
            code: t.code.into(),
            error: t.error.into(),
            source: t.source.to_string(),
            incident: t.incident.map(int),
        }
    }
}

impl From<Step> for IncidentStepDto {
    fn from(s: Step) -> Self {
        Self {
            at: int(s.at),
            component: s.component,
            text: s.text,
        }
    }
}

impl From<music_diagnostics::Incident> for IncidentDto {
    fn from(i: music_diagnostics::Incident) -> Self {
        let f = i.facts;
        Self {
            id: int(i.id),
            at: int(i.at),
            last_at: int(i.last_at),
            count: i.count,
            category: match i.category {
                Category::Playback => IncidentCategoryDto::Playback,
                Category::Recovered => IncidentCategoryDto::Recovered,
                Category::Problem => IncidentCategoryDto::Problem,
            },
            component: i.component,
            code: i.code,
            message: i.message,
            source: f.source,
            connection: f.connection,
            position_ms: f.position_ms.map(int),
            duration_ms: f.duration_ms.map(int),
            outcome: f.outcome.map(|o| match o {
                Outcome::Recovered => IncidentOutcomeDto::Recovered,
                Outcome::Failed => IncidentOutcomeDto::Failed,
                Outcome::Cancelled => IncidentOutcomeDto::Cancelled,
            }),
            ended_by: f.ended_by,
            attempts: f.attempts,
            elapsed_ms: f.elapsed_ms.map(int),
            http_status: f.http_status,
            position_kept: f.position_kept,
            timeline: i.timeline.into_iter().map(Into::into).collect(),
        }
    }
}

/// Opens the diagnostics before anything that could report to them starts.
pub(crate) fn begin(env: &HostEnv, reg: Registry) -> Registry {
    // Version 0.1.1 kept its playback notes here. Reports replace them.
    let _ = std::fs::remove_file(env.data_dir.join("crash").join("playback.txt"));
    if !reg.has(Feature::Diagnostics) {
        return reg;
    }
    let d = Diagnostics::open(&env.data_dir.join("diagnostics"));
    if tracing::subscriber::set_global_default(d.capture()).is_err() {
        tracing::warn!("another log subscriber is in place; modules can't report");
    }
    reg.with_diagnostics(d)
}

fn diagnostics() -> Result<Diagnostics, BridgeError> {
    Ok(engine()?.registry().diagnostics().clone())
}

/// What to say about the song that broke, now and after every change; null while there
/// is nothing to say. If the engine isn't started the stream just closes.
pub fn trouble_events(sink: StreamSink<Option<TroubleDto>>) {
    let Ok(engine) = engine() else { return };
    let mut rx = engine.trouble();
    runtime::spawn(async move {
        loop {
            let now = rx.borrow_and_update().clone();
            if sink.add(now.map(Into::into)).is_err() || rx.changed().await.is_err() {
                break;
            }
        }
    });
}

/// Something was added to or removed from the reports.
pub fn diagnostics_changes(sink: StreamSink<i64>) {
    let Some(mut rx) = diagnostics().ok().and_then(|d| d.subscribe()) else {
        return;
    };
    runtime::spawn(async move {
        while rx.changed().await.is_ok() {
            let n = int(*rx.borrow_and_update());
            if sink.add(n).is_err() {
                break;
            }
        }
    });
}

/// Everything kept.
pub async fn diagnostics_read() -> Result<DiagnosticsDto, BridgeError> {
    let d = diagnostics()?;
    Ok(DiagnosticsDto {
        incidents: d.incidents().into_iter().map(Into::into).collect(),
        used_bytes: int(d.used()),
        limit_bytes: int(d.limit()),
        cleared_at: int(d.cleared_at()),
    })
}

/// What the app did in the minute before `at`, for a crash the system remembers.
pub async fn steps_before(at: i64) -> Result<Vec<IncidentStepDto>, BridgeError> {
    let at = u64::try_from(at).unwrap_or(0);
    let steps = diagnostics()?.before(at);
    Ok(steps.into_iter().map(Into::into).collect())
}

/// A part of the app that runs in Flutter reports a problem.
#[flutter_rust_bridge::frb(sync)]
pub fn report_problem(component: String, code: String, message: String) -> Result<(), BridgeError> {
    diagnostics()?.report(Report::new(Category::Problem, &component, &code, &message));
    Ok(())
}

#[flutter_rust_bridge::frb(sync)]
pub fn clear_diagnostics() -> Result<(), BridgeError> {
    diagnostics()?.clear();
    Ok(())
}

/// Clamped to what is allowed.
#[flutter_rust_bridge::frb(sync)]
pub fn set_diagnostics_limit(bytes: i64) -> Result<(), BridgeError> {
    diagnostics()?.set_limit(u64::try_from(bytes).unwrap_or(0));
    Ok(())
}

/// The network the device has now. `online`: null when nobody can tell. `id` tells it from
/// another one of the same kind.
#[flutter_rust_bridge::frb(sync)]
pub fn set_connection(online: Option<bool>, kind: String, id: String) -> Result<(), BridgeError> {
    engine()?.set_connection(Connection { online, kind, id });
    Ok(())
}

pub async fn storage_used() -> Result<StorageDto, BridgeError> {
    let env = engine()?.env().clone();
    runtime::handle()
        .spawn_blocking(move || StorageDto {
            cache: int(size(&env.cache_dir)),
            app_data: int(size(&env.data_dir)),
            saved_music: int(size(&env.music_root)),
        })
        .await
        .map_err(|e| BridgeError {
            kind: "internal".into(),
            message: e.to_string(),
            retryable: false,
        })
}

/// Bytes in a folder. What can't be read counts as nothing; links aren't followed.
fn size(dir: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .map(|e| match e.file_type() {
            Ok(t) if t.is_dir() => size(&e.path()),
            Ok(t) if t.is_file() => e.metadata().map_or(0, |m| m.len()),
            _ => 0,
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_sizes_add_up() {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::create_dir(dir.path().join("in")).expect("dir");
        std::fs::write(dir.path().join("a"), [0; 10]).expect("write");
        std::fs::write(dir.path().join("in/b"), [0; 5]).expect("write");
        assert_eq!(size(dir.path()), 15);
        assert_eq!(size(&dir.path().join("missing")), 0);
    }
}
