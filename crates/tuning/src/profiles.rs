//! Which tuning belongs to which output, and what is known about the listener. Kept in
//! the library, so it needs no network.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::hearing::Hearing;
use crate::listen::Gains;
use crate::tune::{Match, Tuning};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Basis {
    /// From published measurements of both headphones.
    Measured {
        device: String,
        /// Who measured the device and the target, for the credit line.
        sources: Vec<String>,
    },
    /// From the listening test.
    Estimate,
}

/// The sound a tuning aims for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Target {
    /// The sound most people like in studies, without favouring anything.
    Neutral,
    /// Another headphone, by its name in the database.
    Model(String),
    /// What the listener chose in the listening test.
    Mine,
}

/// What a listener likes, found on a measured device. That device's own faults were
/// corrected first, so it holds for every other measured device too.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Taste {
    /// The headphone they started from. `None`: neutral.
    pub from: Option<String>,
    /// What they changed.
    pub gains: Gains,
}

/// What is known about the person, whatever they listen with.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Listener {
    pub taste: Option<Taste>,
    pub hearing: Option<Hearing>,
    /// Whether the weaker ear is helped.
    pub hearing_on: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Saved {
    pub basis: Basis,
    pub target: Target,
    pub tuning: Tuning,
    /// Unknown for an estimate: without a measurement there is nothing to compare.
    pub quality: Option<Match>,
    /// The plain listening-test result an estimate was made from, so another target
    /// can be picked without taking the test again.
    #[serde(default)]
    pub liked: Option<Tuning>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(from = "StoredProfile")]
pub struct OutputProfile {
    /// Off keeps the tuning but plays the original sound.
    pub enabled: bool,
    /// The listener said it is a speaker. Android can't always tell one from
    /// headphones.
    pub speaker: bool,
    pub tuning: Option<Saved>,
    /// Tunings from [`PerMode`] that weren't in use. Nothing shows them; they are only
    /// kept so that the update deletes nothing the listener made.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    older: Vec<Saved>,
}

/// An [`OutputProfile`] as saved by any version.
#[derive(Deserialize)]
struct StoredProfile {
    enabled: bool,
    #[serde(default)]
    speaker: bool,
    #[serde(default)]
    tuning: Option<Saved>,
    #[serde(default)]
    older: Vec<Saved>,
    #[serde(flatten)]
    per_mode: Option<PerMode>,
}

/// Up to 0.1.3 an output had a tuning for each noise-cancelling mode, and the listener
/// chose the mode in the app.
#[derive(Deserialize)]
struct PerMode {
    mode: String,
    saved: BTreeMap<String, Saved>,
}

impl From<StoredProfile> for OutputProfile {
    fn from(s: StoredProfile) -> Self {
        let mut p = Self {
            enabled: s.enabled,
            speaker: s.speaker,
            tuning: s.tuning,
            older: s.older,
        };
        if let Some(PerMode { mode, mut saved }) = s.per_mode {
            // The one in use. If that mode had none, one made for another mode, which
            // could no longer be reached otherwise.
            p.tuning = saved
                .remove(&mode)
                .or_else(|| saved.pop_first().map(|(_, s)| s));
            p.older.extend(saved.into_values());
        }
        p
    }
}

/// Everything the feature saves.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profiles {
    pub listener: Listener,
    /// By output ID.
    outputs: BTreeMap<String, OutputProfile>,
}

impl Profiles {
    pub fn get(&self, output: &str) -> OutputProfile {
        self.outputs.get(output).cloned().unwrap_or_default()
    }

    pub fn update(&mut self, output: &str, f: impl FnOnce(&mut OutputProfile)) {
        let p = self.outputs.entry(output.to_owned()).or_default();
        f(p);
        if *p == OutputProfile::default() {
            self.outputs.remove(output);
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn saved(target: &str) -> Saved {
        Saved {
            basis: Basis::Estimate,
            target: Target::Model(target.into()),
            tuning: Tuning::default(),
            quality: None,
            liked: None,
        }
    }

    fn target(p: &OutputProfile) -> Option<&Target> {
        p.tuning.as_ref().map(|s| &s.target)
    }

    #[test]
    fn outputs_dont_share_tunings() {
        let mut p = Profiles::default();
        p.update("buds", |o| o.tuning = Some(saved("one")));
        assert!(p.get("speaker").tuning.is_none());
        assert_eq!(target(&p.get("buds")), Some(&Target::Model("one".into())));
    }

    #[test]
    fn survives_being_stored() {
        let mut p = Profiles::default();
        p.update("buds", |o| {
            o.enabled = true;
            o.tuning = Some(saved("x"));
            o.older = vec![saved("y")];
        });
        let text = serde_json::to_string(&p).unwrap();
        assert_eq!(serde_json::from_str::<Profiles>(&text).unwrap(), p);
    }

    /// As 0.1.3 stored it.
    fn per_mode(mode: &str, with_tuning: &[&str]) -> OutputProfile {
        let all: serde_json::Map<_, _> = with_tuning
            .iter()
            .map(|m| ((*m).to_owned(), serde_json::to_value(saved(m)).unwrap()))
            .collect();
        let text = serde_json::json!({
            "outputs": { "buds": { "mode": mode, "enabled": true, "speaker": true, "saved": all } }
        });
        let p: Profiles = serde_json::from_value(text).unwrap();
        // Still the same after it is saved in today's form.
        let again = serde_json::to_string(&p).unwrap();
        assert_eq!(serde_json::from_str::<Profiles>(&again).unwrap(), p);
        p.get("buds")
    }

    #[test]
    fn a_tuning_per_mode_becomes_one() {
        let all = ["normal", "noise_cancelling", "transparency"];
        for mode in all {
            let p = per_mode(mode, &all);
            assert!(p.enabled && p.speaker);
            assert_eq!(target(&p), Some(&Target::Model(mode.into())));
            assert_eq!(p.older.len(), 2);
        }
        // Left in a mode without a tuning: the one they made is used.
        let p = per_mode("noise_cancelling", &["transparency"]);
        assert_eq!(target(&p), Some(&Target::Model("transparency".into())));
        assert!(p.older.is_empty());
        assert!(per_mode("transparency", &[]).tuning.is_none());
    }
}
