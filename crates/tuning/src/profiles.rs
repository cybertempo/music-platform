//! Which tuning belongs to which output. Kept in the library, so it needs no network.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::tune::{Match, Tuning};

/// Noise cancelling changes how many earbuds sound, and the app can't see which mode
/// they are in, so each mode has its own tuning and the listener switches.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    /// Devices without noise cancelling, or with it off.
    #[default]
    Normal,
    NoiseCancelling,
    Transparency,
}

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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Saved {
    pub basis: Basis,
    /// The headphone it imitates. `None`: neutral if measured, the listener's own
    /// taste if from the test.
    pub target: Option<String>,
    pub tuning: Tuning,
    /// Unknown for an estimate: without a measurement there is nothing to compare.
    pub quality: Option<Match>,
    /// The plain listening-test result an estimate was made from, so another target
    /// can be picked without taking the test again.
    #[serde(default)]
    pub liked: Option<Tuning>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct OutputProfile {
    pub mode: Mode,
    /// Off keeps the tuning but plays the original sound.
    pub enabled: bool,
    pub saved: BTreeMap<Mode, Saved>,
}

impl OutputProfile {
    pub fn current(&self) -> Option<&Saved> {
        self.saved.get(&self.mode)
    }
    /// What should play now.
    pub fn active(&self) -> Option<&Tuning> {
        self.current().filter(|_| self.enabled).map(|s| &s.tuning)
    }
}

/// Every output's profile, by output ID.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Profiles(BTreeMap<String, OutputProfile>);

impl Profiles {
    pub fn get(&self, output: &str) -> OutputProfile {
        self.0.get(output).cloned().unwrap_or_default()
    }

    pub fn update(&mut self, output: &str, f: impl FnOnce(&mut OutputProfile)) {
        let p = self.0.entry(output.to_owned()).or_default();
        f(p);
        if *p == OutputProfile::default() {
            self.0.remove(output);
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
            target: Some(target.into()),
            tuning: Tuning::default(),
            quality: None,
            liked: None,
        }
    }

    #[test]
    fn outputs_and_modes_dont_share_tunings() {
        let mut p = Profiles::default();
        p.update("buds", |o| {
            o.enabled = true;
            o.saved.insert(Mode::Normal, saved("one"));
            o.saved.insert(Mode::NoiseCancelling, saved("two"));
        });
        assert!(p.get("speaker").active().is_none());
        assert_eq!(
            p.get("buds").current().unwrap().target.as_deref(),
            Some("one")
        );
        p.update("buds", |o| o.mode = Mode::NoiseCancelling);
        assert_eq!(
            p.get("buds").current().unwrap().target.as_deref(),
            Some("two")
        );
        p.update("buds", |o| o.enabled = false);
        assert!(p.get("buds").active().is_none());
        assert!(p.get("buds").current().is_some());
    }

    #[test]
    fn survives_being_stored() {
        let mut p = Profiles::default();
        p.update("buds", |o| {
            o.enabled = true;
            o.saved.insert(Mode::Transparency, saved("x"));
        });
        let text = serde_json::to_string(&p).unwrap();
        assert_eq!(serde_json::from_str::<Profiles>(&text).unwrap(), p);
    }
}
