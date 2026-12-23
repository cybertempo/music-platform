//! Well-regarded headphones worth imitating, and which of them a device can reach.

use crate::curve::Curve;
use crate::db::{Database, Form, Model};
use crate::tune::{Match, preview};

/// Names as in AutoEq's index. Chosen for being widely recommended and for covering
/// different sounds, not only the most expensive.
const IN_EAR: &[&str] = &[
    "Moondrop Blessing 2",
    "Moondrop Variations",
    "ThieAudio Monarch MKII",
    "64 Audio U12t",
    "Etymotic ER4SR",
    "Sony IER-M9",
    "Sony IER-Z1R",
    "Truthear x Crinacle Zero",
    "Truthear Hexa",
    "7Hz Salnotes Zero",
];
const OVER_EAR: &[&str] = &[
    "Sennheiser HD 600",
    "Sennheiser HD 650",
    "Sennheiser HD 800 S",
    "HIFIMAN Sundara (post-2020 earpads)",
    "HIFIMAN Arya",
    "HIFIMAN Susvara",
    "Dan Clark Audio Stealth",
    "Focal Clear",
    "Focal Utopia",
    "AKG K371",
];

/// The reference models of the same kind as the device. In-ears and over-ears reach
/// the ear so differently that copying across is a guess.
pub fn references(db: &Database, form: Form) -> Vec<&Model> {
    let names = match form {
        Form::OverEar => OVER_EAR,
        Form::InEar | Form::Earbud => IN_EAR,
    };
    names.iter().filter_map(|n| db.get(n)).collect()
}

#[derive(Debug, Clone, PartialEq)]
pub struct Suggestion {
    pub model: String,
    pub expected: Match,
}

/// Ranks references by how closely the device can safely sound like each. A driver
/// that would need bass it can't make ends up lower by itself: the boost is capped, so
/// more of the difference is left. Between equal results, less correction wins.
pub fn rank(device: &Curve, references: &[(String, Curve)]) -> Vec<Suggestion> {
    let score =
        |m: &Match| m.after_db + 0.15 * m.before_db + if m.bass_limited { 1.0 } else { 0.0 };
    let mut out: Vec<Suggestion> = references
        .iter()
        .map(|(model, curve)| Suggestion {
            model: model.clone(),
            expected: preview(device, curve),
        })
        .collect();
    out.sort_by(|a, b| score(&a.expected).total_cmp(&score(&b.expected)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_driver_without_deep_bass_is_not_told_to_copy_a_bass_monster() {
        let weak = Curve::from_fn(|f| if f < 100.0 { -4.0 } else { 0.0 });
        let bassy = Curve::from_fn(|f| if f < 100.0 { 7.0 } else { 0.0 });
        let lean = Curve::from_fn(|f| if f > 2000.0 && f < 5000.0 { 3.0 } else { 0.0 });
        let r = rank(&weak, &[("bassy".into(), bassy), ("lean".into(), lean)]);
        assert_eq!(r[0].model, "lean");
        assert!(r[1].expected.bass_limited);
        assert!(!r[0].expected.bass_limited);
    }
}
