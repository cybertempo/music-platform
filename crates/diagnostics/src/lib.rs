//! # music-diagnostics
//!
//! One place that remembers what went wrong, for every part of the app. A part reports
//! with a plain `tracing::warn!` (see [`capture`]) or with [`Diagnostics::report`].
//!
//! - **Steps**: short lines about what the app did. The last minute of them becomes the
//!   timeline of a problem. They are also written to `events.log` as they happen, which
//!   takes no `fsync`: when a native crash ends the process, the system still has them,
//!   so the next start can say what led to it. Memory alone would be gone.
//! - **Incidents**: the last [`MAX_INCIDENTS`], in `incidents.json`, within a size limit.
//!
//! Nothing is sent anywhere. Every text passes [`clean`] before it is kept, so no link,
//! file name, address or ID is ever on disk.
//!
//! Turned off ([`Diagnostics::off`]) every call does nothing.

#![cfg_attr(test, allow(clippy::unwrap_used))]

pub mod capture;
mod clean;
mod store;

use std::collections::VecDeque;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::sync::watch;

pub use clean::clean;
use store::Store;

/// Incidents kept.
pub const MAX_INCIDENTS: usize = 100;
/// What led to a problem: the steps of this long before it.
pub const HISTORY: Duration = Duration::from_secs(60);
/// The size limit unless the listener changes it, and what they may choose.
pub const DEFAULT_LIMIT: u64 = 1024 * 1024;
pub const MIN_LIMIT: u64 = 128 * 1024;
pub const MAX_LIMIT: u64 = 16 * 1024 * 1024;

/// The same problem again within this time is counted, not listed again.
const SAME_WITHIN_MS: u64 = 10 * 60 * 1000;
/// Steps in one incident: enough from the start and the end.
const TIMELINE: usize = 40;
const MAX_MESSAGE: usize = 300;
const MAX_STEP: usize = 160;
const MAX_NAME: usize = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    /// A song failed, or the listener stepped in while the app tried to get it back.
    Playback,
    /// Something the app got over by itself.
    Recovered,
    /// Anything else: the library, lyrics, updates.
    Problem,
}

/// How an attempt to get the music back ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Recovered,
    Failed,
    /// The listener paused, skipped or chose something else first.
    Cancelled,
}

/// One line of what the app did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Step {
    /// Unix milliseconds.
    pub at: u64,
    pub component: String,
    pub text: String,
}

/// What was measured. A fact nobody measured stays `None`, and a report says so.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Facts {
    pub source: Option<String>,
    pub connection: Option<String>,
    pub position_ms: Option<u64>,
    pub duration_ms: Option<u64>,
    pub outcome: Option<Outcome>,
    /// Why it was cancelled.
    pub ended_by: Option<String>,
    pub attempts: Option<u32>,
    pub elapsed_ms: Option<u64>,
    pub http_status: Option<u16>,
    pub position_kept: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Incident {
    pub id: u64,
    /// When it began, and when it last happened.
    pub at: u64,
    pub last_at: u64,
    pub count: u32,
    pub category: Category,
    pub component: String,
    /// Stable name, e.g. `network`.
    pub code: String,
    pub message: String,
    #[serde(default)]
    pub facts: Facts,
    #[serde(default)]
    pub timeline: Vec<Step>,
}

/// A new incident, see [`Diagnostics::report`].
#[derive(Debug, Clone)]
pub struct Report {
    category: Category,
    component: String,
    code: String,
    message: String,
    facts: Facts,
    since: Option<u64>,
}

impl Report {
    pub fn new(category: Category, component: &str, code: &str, message: &str) -> Self {
        Self {
            category,
            component: component.into(),
            code: code.into(),
            message: message.into(),
            facts: Facts::default(),
            since: None,
        }
    }
    #[must_use]
    pub fn facts(mut self, facts: Facts) -> Self {
        self.facts = facts;
        self
    }
    /// It began at `at` (unix ms), not just now.
    #[must_use]
    pub fn since(mut self, at: u64) -> Self {
        self.since = Some(at);
        self
    }
}

struct Inner {
    now: fn() -> u64,
    store: Mutex<Store>,
    changed: watch::Sender<u64>,
    /// Wakes the thread that writes `incidents.json`.
    write: std::sync::mpsc::Sender<Option<std::sync::mpsc::Sender<()>>>,
}

/// Cheap to clone; all clones share state.
#[derive(Clone, Default)]
pub struct Diagnostics(Option<Arc<Inner>>);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

impl Diagnostics {
    /// Remembers nothing.
    pub fn off() -> Self {
        Self(None)
    }

    pub fn is_on(&self) -> bool {
        self.0.is_some()
    }

    /// Keeps its files in `dir`, with what earlier runs left there. A folder that can't
    /// be used only means nothing outlives this run.
    pub fn open(dir: &Path) -> Self {
        Self::open_at(dir, unix_ms)
    }

    fn open_at(dir: &Path, now: fn() -> u64) -> Self {
        let (write, wake) = std::sync::mpsc::channel::<Option<std::sync::mpsc::Sender<()>>>();
        let inner = Arc::new(Inner {
            now,
            store: Mutex::new(Store::open(dir)),
            changed: watch::Sender::new(0),
            write,
        });
        let weak = Arc::downgrade(&inner);
        // Reports are made while the engine holds its locks, so the disk is somebody
        // else's business.
        let spawned = std::thread::Builder::new()
            .name("diagnostics".into())
            .spawn(move || {
                while let Ok(first) = wake.recv() {
                    let asked: Vec<_> = std::iter::once(first).chain(wake.try_iter()).collect();
                    if let Some(inner) = weak.upgrade() {
                        let (path, text) = lock(&inner.store).file();
                        store::replace(&path, &text);
                    }
                    for done in asked.into_iter().flatten() {
                        let _ = done.send(());
                    }
                }
            });
        drop(spawned);
        Self(Some(inner))
    }

    /// The `tracing` subscriber that reports for every module.
    pub fn capture(&self) -> capture::Capture {
        capture::Capture::new(self.clone())
    }

    /// Notes what the app just did, as context for a later problem.
    pub fn step(&self, component: &str, text: &str) {
        let Some(i) = &self.0 else { return };
        let step = Step {
            at: (i.now)(),
            component: clean(component, MAX_NAME),
            text: clean(text, MAX_STEP),
        };
        lock(&i.store).add_step(step);
    }

    /// Keeps a problem, with the steps that led to it. Returns its ID.
    pub fn report(&self, r: Report) -> Option<u64> {
        let i = self.0.as_ref()?;
        let now = (i.now)();
        let at = r.since.unwrap_or(now).min(now);
        let mut facts = r.facts;
        for f in [
            &mut facts.source,
            &mut facts.connection,
            &mut facts.ended_by,
        ] {
            *f = f.take().map(|s| clean(&s, MAX_NAME));
        }
        let mut s = lock(&i.store);
        let history = HISTORY.as_millis() as u64;
        let timeline = shorten(s.steps(at.saturating_sub(history), now));
        let id = s.add(Incident {
            id: 0,
            at,
            last_at: now,
            count: 1,
            category: r.category,
            component: clean(&r.component, MAX_NAME),
            code: clean(&r.code, MAX_NAME),
            message: clean(&r.message, MAX_MESSAGE),
            facts,
            timeline,
        });
        drop(s);
        self.saved_soon();
        Some(id)
    }

    /// Everything kept, the newest first.
    pub fn incidents(&self) -> Vec<Incident> {
        self.0
            .as_ref()
            .map(|i| lock(&i.store).incidents.iter().rev().cloned().collect())
            .unwrap_or_default()
    }

    /// What the app did in the last minute before `at`, also in an earlier run: what led
    /// to a crash the system remembers.
    pub fn before(&self, at: u64) -> Vec<Step> {
        let Some(i) = &self.0 else { return Vec::new() };
        let from = at.saturating_sub(HISTORY.as_millis() as u64);
        shorten(lock(&i.store).steps(from, at))
    }

    /// Forgets everything. Problems from before now that others remember (Android's own
    /// crash records) are to be left out from here on, see [`Self::cleared_at`].
    pub fn clear(&self) {
        let Some(i) = &self.0 else { return };
        lock(&i.store).clear((i.now)());
        self.saved_soon();
    }

    pub fn cleared_at(&self) -> u64 {
        self.0.as_ref().map_or(0, |i| lock(&i.store).cleared_at)
    }

    /// Most bytes the reports may take, within [`MIN_LIMIT`] and [`MAX_LIMIT`].
    pub fn set_limit(&self, bytes: u64) {
        let Some(i) = &self.0 else { return };
        lock(&i.store).set_limit(bytes.clamp(MIN_LIMIT, MAX_LIMIT));
        self.saved_soon();
    }

    pub fn limit(&self) -> u64 {
        self.0
            .as_ref()
            .map_or(DEFAULT_LIMIT, |i| lock(&i.store).limit)
    }

    /// Bytes taken now.
    pub fn used(&self) -> u64 {
        self.0.as_ref().map_or(0, |i| lock(&i.store).used())
    }

    /// Changes whenever the incidents do.
    pub fn subscribe(&self) -> Option<watch::Receiver<u64>> {
        self.0.as_ref().map(|i| i.changed.subscribe())
    }

    /// Waits until everything reported so far is on disk.
    pub fn flush(&self) {
        let Some(i) = &self.0 else { return };
        let (tx, rx) = std::sync::mpsc::channel();
        if i.write.send(Some(tx)).is_ok() {
            let _ = rx.recv_timeout(Duration::from_secs(5));
        }
    }

    fn saved_soon(&self) {
        let Some(i) = &self.0 else { return };
        let _ = i.write.send(None);
        i.changed.send_modify(|n| *n += 1);
    }
}

/// The beginning and the end of a long history.
fn shorten(mut steps: VecDeque<Step>) -> Vec<Step> {
    if steps.len() > TIMELINE {
        let half = TIMELINE / 2;
        steps.drain(half..steps.len() - half);
    }
    steps.into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    thread_local! { static NOW: Cell<u64> = const { Cell::new(1_000_000) }; }
    fn now() -> u64 {
        NOW.get()
    }
    fn later(ms: u64) {
        NOW.set(NOW.get() + ms);
    }
    fn open(dir: &Path) -> Diagnostics {
        Diagnostics::open_at(dir, now)
    }
    fn problem(code: &str) -> Report {
        Report::new(Category::Problem, "library", code, "it broke")
    }

    #[test]
    fn a_report_holds_the_last_minute() {
        let dir = tempfile::tempdir().unwrap();
        let d = open(dir.path());
        d.step("engine", "long ago");
        later(61_000);
        d.step("engine", "just before");
        later(5_000);
        d.report(problem("x"));
        let texts: Vec<_> = d.incidents()[0]
            .timeline
            .iter()
            .map(|s| s.text.clone())
            .collect();
        assert_eq!(texts, ["just before"]);
    }

    #[test]
    fn reports_and_the_steps_before_a_crash_outlive_the_app() {
        let dir = tempfile::tempdir().unwrap();
        let d = open(dir.path());
        d.step("engine", "playing");
        d.report(problem("x"));
        d.set_limit(2 * 1024 * 1024);
        d.flush();
        // Only what is on disk is left: no goodbye, as in a crash.
        std::mem::forget(d.clone());
        let crash = now() + 1_000;
        later(3_600_000);
        let next = open(dir.path());
        assert_eq!(next.incidents(), d.incidents());
        assert_eq!(next.limit(), 2 * 1024 * 1024);
        assert_eq!(next.before(crash)[0].text, "playing");
        let old = next.incidents()[0].id;
        assert_ne!(next.report(problem("y")), Some(old));
    }

    #[test]
    fn a_repeated_problem_is_counted() {
        let dir = tempfile::tempdir().unwrap();
        let d = open(dir.path());
        for _ in 0..5 {
            d.report(problem("x"));
            later(1_000);
        }
        d.report(problem("y"));
        later(SAME_WITHIN_MS + 1);
        d.report(problem("x"));
        let counts: Vec<_> = d.incidents().iter().map(|i| i.count).collect();
        assert_eq!(counts, [1, 1, 5]);
        // Failed songs are each worth their own report.
        for _ in 0..2 {
            d.report(Report::new(Category::Playback, "player", "network", "m"));
        }
        assert_eq!(d.incidents().len(), 5);
    }

    #[test]
    fn many_small_problems_do_not_push_out_a_failed_song() {
        let dir = tempfile::tempdir().unwrap();
        let d = open(dir.path());
        d.report(Report::new(Category::Playback, "player", "network", "m"));
        for i in 0..150 {
            d.report(problem(&format!("p{i}")));
        }
        let all = d.incidents();
        assert_eq!(all.len(), MAX_INCIDENTS);
        assert_eq!(all[0].code, "p149");
        assert_eq!(all[MAX_INCIDENTS - 1].category, Category::Playback);
    }

    #[test]
    fn the_size_limit_holds() {
        let dir = tempfile::tempdir().unwrap();
        let d = open(dir.path());
        d.set_limit(0);
        assert_eq!(d.limit(), MIN_LIMIT);
        for i in 0..400 {
            d.step("engine", &format!("step {i} {}", "word ".repeat(30)));
            d.report(problem(&format!("p{i}")));
        }
        d.flush();
        let on_disk: u64 = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|f| f.unwrap().metadata().unwrap().len())
            .sum();
        assert!(on_disk <= MIN_LIMIT, "{on_disk}");
        assert!(d.incidents().len() > 5);
    }

    #[test]
    fn clearing_forgets_and_remembers_when() {
        let dir = tempfile::tempdir().unwrap();
        let d = open(dir.path());
        d.step("engine", "playing");
        d.report(problem("x"));
        d.clear();
        d.flush();
        for d in [&d, &open(dir.path())] {
            assert!(d.incidents().is_empty());
            assert!(d.before(now() + 1).is_empty());
            assert_eq!(d.cleared_at(), now());
        }
    }

    #[test]
    fn nothing_private_reaches_the_disk() {
        let dir = tempfile::tempdir().unwrap();
        let d = open(dir.path());
        let private = "https://a.example/x?sig=TOPSECRET /sdcard/TOPSECRET.mp3";
        d.step(private, private);
        d.report(
            Report::new(Category::Problem, private, private, private).facts(Facts {
                source: Some(private.into()),
                connection: Some(private.into()),
                ended_by: Some(private.into()),
                ..Default::default()
            }),
        );
        d.flush();
        for f in std::fs::read_dir(dir.path()).unwrap() {
            let text = std::fs::read_to_string(f.unwrap().path()).unwrap();
            assert!(
                !text.contains("TOPSECRET") && !text.contains("example"),
                "{text}"
            );
        }
    }

    #[test]
    fn a_damaged_file_starts_over() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("incidents.json"), "{ half a fi").unwrap();
        std::fs::write(dir.path().join("events.log"), [0xff, 0xfe, b'\n']).unwrap();
        let d = open(dir.path());
        assert!(d.incidents().is_empty());
        d.report(problem("x"));
        d.flush();
        assert_eq!(open(dir.path()).incidents().len(), 1);
    }

    #[test]
    fn off_does_nothing() {
        let d = Diagnostics::off();
        d.step("a", "b");
        assert_eq!(d.report(problem("x")), None);
        d.clear();
        d.set_limit(1);
        d.flush();
        assert!(d.incidents().is_empty() && d.subscribe().is_none() && !d.is_on());
    }
}
