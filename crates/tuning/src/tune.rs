//! Turning "make this sound like that" into filters the player can run.

use music_core::FilterSegment;
use serde::{Deserialize, Serialize};

use crate::curve::{Curve, grid};
use crate::peq::{Band, fit, response};

/// The most any frequency is boosted. More asks small drivers for bass they can't
/// make, and every dB of boost lowers the overall level by a dB.
pub const MAX_BOOST_DB: f64 = 6.0;
const MAX_CUT_DB: f64 = 12.0;
/// Above this, measurements depend on the ear and the fit; the correction is held
/// level instead of chasing them.
const HOLD_ABOVE_HZ: f64 = 11_000.0;
/// Spare room above the loudest filtered frequency.
const HEADROOM_DB: f64 = 0.2;

/// Filters for one ear only, on top of those for both.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Ears {
    pub left: Vec<Band>,
    pub right: Vec<Band>,
}

/// Filters plus the levels that keep them clean and comparable.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Tuning {
    pub bands: Vec<Band>,
    /// Lowers everything so no boosted frequency can clip. Never positive.
    pub preamp_db: f64,
    /// How loud the filters alone sound, for playing the original at the same loudness
    /// in a comparison. (Louder always seems better, so an unmatched one is unfair.)
    pub loudness_db: f64,
    #[serde(default)]
    pub ears: Ears,
}

impl Tuning {
    pub fn from_bands(bands: Vec<Band>) -> Self {
        Self::new(bands, Ears::default())
    }

    /// The same with `ears` added.
    pub fn with_ears(&self, ears: &Ears) -> Self {
        Self::new(self.bands.clone(), ears.clone())
    }

    /// The same with `bands` added.
    pub fn plus(&self, bands: &[Band]) -> Self {
        Self::new([&self.bands, bands].concat(), self.ears.clone())
    }

    fn new(bands: Vec<Band>, ears: Ears) -> Self {
        if bands.is_empty() && ears == Ears::default() {
            return Self::default();
        }
        let both = response(&bands);
        let left = both.zip(&response(&ears.left), |a, b| a + b);
        let right = both.zip(&response(&ears.right), |a, b| a + b);
        Self {
            preamp_db: round(-(left.max().max(right.max()).max(0.0) + HEADROOM_DB)),
            loudness_db: round((loudness(&left) + loudness(&right)) / 2.0),
            bands,
            ears,
        }
    }

    /// How loud it plays compared with the untouched sound, in dB.
    pub fn level_db(&self) -> f64 {
        self.preamp_db + self.loudness_db
    }

    pub fn response(&self) -> Curve {
        response(&self.bands)
    }

    /// The filters for the player, with `extra_db` (never positive) more level.
    fn at_level(&self, extra_db: f64) -> Vec<FilterSegment> {
        let level = self.preamp_db + extra_db.min(0.0);
        let mut out = Vec::new();
        if level < 0.0 {
            out.push(FilterSegment::gain("tuning_level", level));
        }
        // A mono track has neither ear's channel, so those filters pass it unchanged.
        for (label, bands, channel) in [
            ("tuning", &self.bands, ""),
            ("tuning_left", &self.ears.left, ":c=FL"),
            ("tuning_right", &self.ears.right, ":c=FR"),
        ] {
            if bands.is_empty() {
                continue;
            }
            out.push(FilterSegment {
                label: label.into(),
                lavfi: bands
                    .iter()
                    .map(|b| {
                        format!(
                            "equalizer=f={}:t=q:w={}:g={}{channel}",
                            b.hz, b.q, b.gain_db
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(","),
            });
        }
        out
    }

    pub fn segments(&self) -> Vec<FilterSegment> {
        self.at_level(0.0)
    }

    /// The untouched sound, as loud as the tuned one.
    pub fn matched_original(&self) -> Vec<FilterSegment> {
        let level = self.level_db().min(0.0);
        if level == 0.0 {
            return Vec::new();
        }
        vec![FilterSegment::gain("tuning_level", level)]
    }

    /// `self` and `other` at the same loudness, as loud as both can be.
    pub fn matched_pair(&self, other: &Self) -> (Vec<FilterSegment>, Vec<FilterSegment>) {
        let common = self.level_db().min(other.level_db());
        (
            self.at_level(common - self.level_db()),
            other.at_level(common - other.level_db()),
        )
    }
}

/// How well a tuning reaches its target.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Match {
    /// Difference from the target without the tuning, in dB.
    pub before_db: f64,
    /// Difference left with it.
    pub after_db: f64,
    /// The target has deeper bass than this device is asked to make.
    pub bass_limited: bool,
}

/// What to add to a headphone with `device`'s error for it to have `target`'s.
fn wanted(device: &Curve, target: &Curve) -> Curve {
    target
        .zip(device, |t, d| t - d)
        .centred()
        .held_above(HOLD_ABOVE_HZ)
}

fn safe(wanted: &Curve) -> Curve {
    wanted.map(|g| g.clamp(-MAX_CUT_DB, MAX_BOOST_DB))
}

/// Filters that make `device` sound like `target` (both as errors from neutral; flat
/// means neutral itself).
pub fn make_like(device: &Curve, target: &Curve) -> (Tuning, Match) {
    let wanted = wanted(device, target);
    let t = Tuning::from_bands(fit(&safe(&wanted)));
    let left = wanted.zip(&t.response(), |w, r| w - r);
    (t, judge(&wanted, &left))
}

/// How well [`make_like`] would do, without the work of fitting filters.
pub fn preview(device: &Curve, target: &Curve) -> Match {
    let wanted = wanted(device, target);
    let left = wanted.zip(&safe(&wanted), |w, s| w - s);
    judge(&wanted, &left)
}

fn judge(wanted: &Curve, left: &Curve) -> Match {
    Match {
        before_db: round(wanted.unevenness_db()),
        after_db: round(left.unevenness_db()),
        // Centred: a fit may sit higher or lower overall, which the preamp evens out.
        bass_limited: left.centred().mean_over(30.0..=100.0) > 1.5,
    }
}

/// Loudness change of a response on music-like (pink) sound, weighted for the ear
/// like ITU-R BS.1770: bass counts less, treble a little more.
pub fn loudness(r: &Curve) -> f64 {
    let (mut with, mut without) = (0.0, 0.0);
    for (hz, g) in grid().iter().zip(r.values()) {
        let low = (hz / 60.0).powi(4) / (1.0 + (hz / 60.0).powi(4));
        let high = 1.0 + 1.5 * (hz / 1700.0).powi(4) / (1.0 + (hz / 1700.0).powi(4));
        let w = low * high;
        with += w * 10f64.powf(g / 10.0);
        without += w;
    }
    10.0 * (with / without).log10()
}

fn round(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bump(at: f64, gain_db: f64) -> Curve {
        response(&[Band {
            hz: at,
            q: 0.8,
            gain_db,
        }])
    }

    #[test]
    fn one_headphone_takes_on_anothers_sound() {
        let mine = bump(200.0, 5.0);
        let theirs = bump(3000.0, 3.0);
        let (t, m) = make_like(&mine, &theirs);
        assert!(m.before_db > 1.5);
        assert!(m.after_db < 0.4, "{m:?}");
        // What I hear: my error plus the filters. It should be their error.
        let heard = mine.zip(&t.response(), |a, b| a + b);
        assert!(heard.zip(&theirs, |a, b| a - b).unevenness_db() < 0.4);
        assert!(!m.bass_limited);
    }

    #[test]
    fn the_quick_preview_agrees_with_the_real_filters() {
        for (mine, theirs) in [
            (bump(60.0, -9.0), Curve::flat()),
            (bump(3000.0, 6.0), bump(50.0, 5.0)),
            (Curve::flat(), bump(1000.0, -8.0)),
        ] {
            let (quick, (_, real)) = (preview(&mine, &theirs), make_like(&mine, &theirs));
            assert_eq!(quick.bass_limited, real.bass_limited, "{quick:?} {real:?}");
            assert!((quick.after_db - real.after_db).abs() < 0.5);
        }
    }

    #[test]
    fn boosts_are_capped_and_never_clip() {
        let no_bass = Curve::from_fn(|f| if f < 150.0 { -20.0 } else { 0.0 });
        let (t, m) = make_like(&no_bass, &Curve::flat());
        assert!(t.response().max() <= MAX_BOOST_DB + 1.0);
        assert!(t.response().max() + t.preamp_db <= 0.0);
        assert!(m.bass_limited);
        assert!(m.after_db > 3.0);
    }

    #[test]
    fn a_headphone_already_like_the_target_is_left_alone() {
        let a = bump(500.0, 4.0);
        let (t, _) = make_like(&a, &a);
        assert_eq!(t, Tuning::default());
        assert!(t.segments().is_empty() && t.matched_original().is_empty());
    }

    #[test]
    fn one_ear_can_get_more_without_clipping() {
        let b = |hz| Band {
            hz,
            q: 1.4,
            gain_db: 4.0,
        };
        let t = Tuning::from_bands(vec![b(60.0)]).with_ears(&Ears {
            left: vec![],
            right: vec![b(60.0), b(4000.0)],
        });
        assert!(t.preamp_db <= -8.0);
        let text: Vec<_> = t.segments().into_iter().map(|s| s.lavfi).collect();
        assert_eq!(text.len(), 3);
        assert!(!text[1].contains(":c="));
        assert_eq!(text[2].matches(":c=FR").count(), 2);
    }

    #[test]
    fn comparisons_are_level_matched_without_clipping() {
        let a = Tuning::from_bands(vec![Band {
            hz: 3000.0,
            q: 0.5,
            gain_db: 6.0,
        }]);
        let b = Tuning::from_bands(vec![Band {
            hz: 3000.0,
            q: 0.5,
            gain_db: -6.0,
        }]);
        assert!(a.loudness_db > 1.0 && b.loudness_db < -1.0);
        let level = |s: &[FilterSegment]| -> f64 {
            s.iter()
                .find(|s| s.label == "tuning_level")
                .and_then(|s| s.lavfi.rsplit_once("g=")?.1.parse().ok())
                .unwrap_or(0.0)
        };
        let (x, y) = a.matched_pair(&b);
        assert!(((level(&x) + a.loudness_db) - (level(&y) + b.loudness_db)).abs() < 0.02);
        assert!(level(&x) <= a.preamp_db && level(&y) <= b.preamp_db);
        assert!(level(&a.matched_original()) <= 0.0);
    }
}
