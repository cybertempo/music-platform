//! Turns the warnings the engine's modules already log into reports, so a module needs
//! no code of its own to be covered:
//!
//! - `tracing::warn!` / `error!`: a problem;
//! - with `report = "recovered"`: a problem the app fixed by itself;
//! - with `report = "step"`, and `tracing::info!`: only a line in what led to a problem.
//!
//! `code = "…"` names the problem; the same one again within minutes is counted instead
//! of listed twice. Of the fields only the ones in [`TOLD`] are kept, so a field added
//! later that names a song or a file can't end up in a report by accident.

use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id, Record};
use tracing::{Event, Level, Metadata, Subscriber, level_filters::LevelFilter};

use crate::{Category, Diagnostics, Report};

/// The first part of the names our own crates go by.
const OURS: [&str; 5] = ["music_", "source_", "resolver_", "rust_lib_", "hub_"];

const TOLD: [&str; 5] = ["error", "resolver", "plugin", "chunk", "kind"];

/// The app's `tracing` subscriber.
pub struct Capture(Diagnostics);

impl Capture {
    pub(crate) fn new(d: Diagnostics) -> Self {
        Self(d)
    }
}

#[derive(Default)]
struct Fields {
    message: String,
    told: Vec<String>,
    report: String,
    code: String,
}

impl Fields {
    fn take(&mut self, field: &Field, value: String) {
        match field.name() {
            "message" => self.message = value,
            "report" => self.report = value,
            "code" => self.code = value,
            "error" => self.told.push(value),
            n if TOLD.contains(&n) => self.told.push(format!("{n} {value}")),
            _ => {}
        }
    }
}

impl Visit for Fields {
    fn record_str(&mut self, field: &Field, value: &str) {
        self.take(field, value.to_owned());
    }
    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        self.take(field, format!("{value:?}"));
    }
}

/// `music_cache::proxy` → `cache`; the app's own bridge crate → the module's name.
fn component(target: &str) -> String {
    let krate = target.split("::").next().unwrap_or(target);
    let name = if krate.starts_with("rust_lib_") {
        target.rsplit("::").next().unwrap_or(krate)
    } else {
        krate.strip_prefix("music_").unwrap_or(krate)
    };
    name.replace('_', " ")
}

/// `couldn't save the queue` → `couldnt_save_the_queue`
fn slug(message: &str) -> String {
    let words: Vec<String> = message
        .split_whitespace()
        .map(|w| w.chars().filter(char::is_ascii_alphanumeric).collect())
        .filter(|w: &String| !w.is_empty())
        .take(6)
        .collect();
    words.join("_").to_lowercase()
}

impl Subscriber for Capture {
    fn enabled(&self, m: &Metadata<'_>) -> bool {
        m.is_event() && *m.level() <= Level::INFO && OURS.iter().any(|o| m.target().starts_with(o))
    }
    fn max_level_hint(&self) -> Option<LevelFilter> {
        Some(LevelFilter::INFO)
    }
    fn event(&self, event: &Event<'_>) {
        let mut f = Fields::default();
        event.record(&mut f);
        let from = component(event.metadata().target());
        let mut text = f.message.clone();
        if !f.told.is_empty() {
            text = format!("{text}: {}", f.told.join(", "));
        }
        let category = match f.report.as_str() {
            "recovered" => Category::Recovered,
            "step" => return self.0.step(&from, &text),
            _ if *event.metadata().level() == Level::INFO => return self.0.step(&from, &text),
            _ => Category::Problem,
        };
        let code = if f.code.is_empty() {
            slug(&f.message)
        } else {
            f.code
        };
        self.0.report(Report::new(category, &from, &code, &text));
    }

    // Spans aren't used here.
    fn new_span(&self, _: &Attributes<'_>) -> Id {
        Id::from_u64(1)
    }
    fn record(&self, _: &Id, _: &Record<'_>) {}
    fn record_follows_from(&self, _: &Id, _: &Id) {}
    fn enter(&self, _: &Id) {}
    fn exit(&self, _: &Id) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    fn captured(f: impl FnOnce()) -> Diagnostics {
        let dir = tempfile::tempdir().expect("tempdir");
        let d = Diagnostics::open(dir.path());
        tracing::subscriber::with_default(d.capture(), f);
        d
    }

    #[test]
    fn a_warning_is_a_problem_without_its_private_fields() {
        let d = captured(|| {
            for _ in 0..3 {
                tracing::warn!(target: "music_library::db", track = "ytmusic:x", error = "disk full", "couldn't save the queue");
            }
        });
        let all = d.incidents();
        assert_eq!(all.len(), 1);
        let i = &all[0];
        assert_eq!(
            (i.category, i.component.as_str(), i.code.as_str(), i.count),
            (Category::Problem, "library", "couldnt_save_the_queue", 3)
        );
        assert_eq!(i.message, "couldn't save the queue: disk full");
    }

    #[test]
    fn the_report_field_decides() {
        let d = captured(|| {
            tracing::warn!(target: "music_cache", report = "step", "read failed");
            tracing::info!(target: "music_cache", "trimmed");
            tracing::warn!(target: "music_cache", report = "recovered", code = "cache_damaged", chunk = 3, "fetching it again");
            tracing::warn!(target: "reqwest::connect", "not ours");
            tracing::debug!(target: "music_cache", "too much detail");
        });
        let all = d.incidents();
        assert_eq!(all.len(), 1);
        assert_eq!(
            (all[0].category, all[0].code.as_str()),
            (Category::Recovered, "cache_damaged")
        );
        assert_eq!(all[0].message, "fetching it again: chunk 3");
        let before: Vec<_> = all[0].timeline.iter().map(|e| e.text.as_str()).collect();
        assert_eq!(before, ["read failed", "trimmed"]);
    }

    /// A new module is covered without anyone having to remember it.
    #[test]
    fn every_crate_of_the_engine_is_covered() {
        let crates = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        for c in std::fs::read_dir(crates).expect("crates") {
            let toml = c.expect("entry").path().join("Cargo.toml");
            let Ok(text) = std::fs::read_to_string(&toml) else {
                continue;
            };
            let name = text
                .lines()
                .find_map(|l| l.strip_prefix("name = "))
                .expect("a name")
                .trim_matches('"')
                .replace('-', "_");
            assert!(
                OURS.iter().any(|o| name.starts_with(o)),
                "{name} isn't covered"
            );
        }
    }
}
