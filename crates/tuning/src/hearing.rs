//! A short hearing check: which ear hears what less well.
//!
//! Beeps get quieter while they are heard and louder while they aren't (the ascending
//! method audiologists use), at four pitches in each ear. It is **not a medical test**:
//! nobody knows how loud an ordinary headphone plays, so its absolute results mean
//! little. Two things are still useful, and only when they are large:
//!
//! - **One ear against the other**, because both hear through the same kind of driver.
//!   A clear difference is evened out a little ([`Hearing::ears`]).
//! - **High against low pitches**, if the headphone's response is known. That only moves
//!   the listening test's starting point ([`Hearing::lean`]), since hearing tests
//!   predict little of what people like.

use serde::{Deserialize, Serialize};

use crate::curve::Curve;
use crate::peq::Band;
use crate::rng::Rng;
use crate::tune::Ears;

/// The pitches, in the order they are tested. 1 kHz first: the others are read against it.
pub const PITCHES: [f64; 4] = [1000.0, 2000.0, 4000.0, 8000.0];

/// Levels are in dB below the loudest the player can go.
const LOUDEST: f64 = -15.0;
const QUIETEST: f64 = -95.0;
const FIRST: f64 = -45.0;
/// The most beeps per pitch and ear.
const MAX_TRIES: usize = 14;
/// Silent beeps "heard" before the answers can't be trusted.
const MAX_FALSE: usize = 3;
/// Bluetooth can drop sounds quieter than this, and near the top there is no room left
/// for the harder pitches. A first threshold outside means the volume is wrong.
const GOOD_START: std::ops::RangeInclusive<f64> = -75.0..=-35.0;

/// Differences smaller than this are within what repeating the check gives.
const SURE_DB: f64 = 10.0;
/// More doubt for one pitch against another: the ear's and headphone's response count too.
const SURE_PITCH_DB: f64 = 15.0;
/// Hearing aids for mild loss restore about a third to a half; louder music needs less.
const SHARE: f64 = 1.0 / 3.0;
const MOST_DB: f64 = 4.0;
/// A difference between the ears worth having looked at.
const LARGE_DB: f64 = 25.0;

/// How much louder (or quieter) each pitch has to be than 1 kHz for a normal ear on a
/// neutral headphone. Rounded from the standard thresholds; being a few dB off is
/// covered by [`SURE_PITCH_DB`].
const NORMAL: [f64; 4] = [0.0, -2.0, -2.0, 8.0];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ear {
    Left,
    Right,
}

/// The quietest level heard at each of [`PITCHES`]; [`LOUDEST`] if none was.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Hearing {
    left: [f64; 4],
    right: [f64; 4],
    /// The measured headphone it was taken with, if known.
    pub taken_on: Option<String>,
}

impl Hearing {
    /// The gentle lift that brings the weaker ear nearer to the other.
    pub fn ears(&self) -> Ears {
        let lift = |weak: &[f64; 4], good: &[f64; 4]| -> Vec<Band> {
            (0..PITCHES.len())
                .filter_map(|i| {
                    let gain_db = help(weak[i] - good[i], SURE_DB);
                    (gain_db >= 0.5).then_some(Band {
                        hz: PITCHES[i],
                        q: 1.4,
                        gain_db,
                    })
                })
                .collect()
        };
        Ears {
            left: lift(&self.left, &self.right),
            right: lift(&self.right, &self.left),
        }
    }

    /// One ear hears so much less that it is worth checking the fit, then an
    /// audiologist.
    pub fn large_difference(&self) -> bool {
        self.left
            .iter()
            .zip(&self.right)
            .filter(|(l, r)| (*l - *r).abs() >= LARGE_DB)
            .count()
            >= 2
    }

    /// How much more of the voices and treble the better ear might like, in dB.
    /// `device` is the error of the headphone the check was taken with.
    pub fn lean(&self, device: &Curve) -> (f64, f64) {
        let better: [f64; 4] = std::array::from_fn(|i| self.left[i].min(self.right[i]));
        let plays = PITCHES.map(|hz| device.mean_over(hz / 1.2..=hz * 1.2));
        let lacks = |i: usize| (better[i] + plays[i]) - (better[0] + plays[0]) - NORMAL[i];
        (
            help((lacks(1) + lacks(2)) / 2.0, SURE_PITCH_DB),
            help((lacks(2) + lacks(3)) / 2.0, SURE_PITCH_DB),
        )
    }
}

fn help(lacks_db: f64, sure: f64) -> f64 {
    let g = ((lacks_db - sure) * SHARE).clamp(0.0, MOST_DB);
    (g * 10.0).round() / 10.0
}

/// Why a check ended without a result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    /// Turn the phone's volume down, then start again.
    TooLoud,
    /// Turn it up, then start again.
    TooQuiet,
    /// Beeps were "heard" that didn't play.
    Guessing,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    Done(Hearing),
    Failed(Problem),
}

/// The next sound to play.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Beep {
    pub ear: Ear,
    pub hz: f64,
    /// `None`: silence, to see if the listener is guessing.
    pub level_db: Option<f64>,
}

pub struct HearingCheck {
    rng: Rng,
    /// Finished pitches, left ear then right.
    found: Vec<f64>,
    level: f64,
    silent: bool,
    /// Whether the level is going up after a beep that wasn't heard.
    rising: bool,
    /// Levels where a beep was heard on the way up.
    heard: Vec<f64>,
    tries: usize,
    false_yes: usize,
    outcome: Option<Outcome>,
}

impl HearingCheck {
    /// How many pitches are tested, for a progress bar.
    pub const STEPS: usize = PITCHES.len() * 2;

    pub fn new(seed: u64) -> Self {
        Self {
            rng: Rng::new(seed),
            found: Vec::new(),
            level: FIRST,
            silent: false,
            rising: false,
            heard: Vec::new(),
            tries: 0,
            false_yes: 0,
            outcome: None,
        }
    }

    pub fn step(&self) -> usize {
        self.found.len()
    }

    pub fn outcome(&self) -> Option<&Outcome> {
        self.outcome.as_ref()
    }

    pub fn beep(&self) -> Option<Beep> {
        if self.outcome.is_some() {
            return None;
        }
        let i = self.found.len();
        Some(Beep {
            ear: if i < PITCHES.len() {
                Ear::Left
            } else {
                Ear::Right
            },
            hz: PITCHES[i % PITCHES.len()],
            level_db: (!self.silent).then_some(self.level),
        })
    }

    pub fn answer(&mut self, heard: bool) {
        if self.outcome.is_some() {
            return;
        }
        if self.silent {
            self.silent = false;
            self.false_yes += usize::from(heard);
            if self.false_yes >= MAX_FALSE {
                self.outcome = Some(Outcome::Failed(Problem::Guessing));
            }
            return;
        }
        self.tries += 1;
        if heard {
            if self.rising {
                self.heard.push(self.level);
            }
            let twice = self.heard.iter().filter(|l| **l == self.level).count() == 2;
            if twice || self.level <= QUIETEST {
                return self.finish(self.level);
            }
            self.rising = false;
            self.level = (self.level - 10.0).max(QUIETEST);
        } else {
            if self.level >= LOUDEST {
                return self.finish(LOUDEST);
            }
            self.rising = true;
            self.level = (self.level + 5.0).min(LOUDEST);
        }
        if self.tries >= MAX_TRIES {
            // Answers all over the place: the middle of what was heard is the best guess.
            self.heard.sort_by(f64::total_cmp);
            let middle = self.heard.get(self.heard.len() / 2).copied();
            return self.finish(middle.unwrap_or(self.level));
        }
        self.silent = self.rng.unit() < 0.12;
    }

    fn finish(&mut self, threshold: f64) {
        if self.found.is_empty() && !GOOD_START.contains(&threshold) {
            self.outcome = Some(Outcome::Failed(if threshold < *GOOD_START.start() {
                Problem::TooLoud
            } else {
                Problem::TooQuiet
            }));
            return;
        }
        self.found.push(threshold);
        if self.found.len() == Self::STEPS {
            self.outcome = Some(Outcome::Done(Hearing {
                left: std::array::from_fn(|i| self.found[i]),
                right: std::array::from_fn(|i| self.found[i + PITCHES.len()]),
                taken_on: None,
            }));
            return;
        }
        // Clearly audible again for the next pitch.
        self.level = (threshold + 15.0).min(LOUDEST);
        (self.tries, self.rising) = (0, false);
        self.heard.clear();
    }
}

const RATE: u32 = 48_000;

/// Three short beeps in one ear as a 24-bit WAV file. Fine enough for the quietest
/// level; soft edges, so a click never gives a beep away.
pub fn wav(beep: &Beep) -> Vec<u8> {
    const ON: usize = 12_000;
    const GAP: usize = 7_200;
    const EDGE: f64 = 1_440.0;
    let frames = 3 * (ON + GAP);
    let size = (frames * 6) as u32;
    let peak = beep
        .level_db
        .map_or(0.0, |db| 10f64.powf(db / 20.0) * f64::from((1 << 23) - 1));
    let mut out = Vec::with_capacity(44 + size as usize);
    out.extend(b"RIFF");
    out.extend((36 + size).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend(1u16.to_le_bytes()); // PCM
    out.extend(2u16.to_le_bytes()); // stereo
    out.extend(RATE.to_le_bytes());
    out.extend((RATE * 6).to_le_bytes());
    out.extend(6u16.to_le_bytes());
    out.extend(24u16.to_le_bytes());
    out.extend(b"data");
    out.extend(size.to_le_bytes());
    for n in 0..frames {
        let at = n % (ON + GAP);
        let edge = at.min(ON.saturating_sub(at)) as f64 / EDGE;
        let loud = (edge.min(1.0) * std::f64::consts::FRAC_PI_2).sin().powi(2);
        let wave = (std::f64::consts::TAU * beep.hz * n as f64 / f64::from(RATE)).sin();
        let sample = ((peak * loud * wave).round() as i32).to_le_bytes();
        let (quiet, tone) = ([0; 3], [sample[0], sample[1], sample[2]]);
        let (l, r) = match beep.ear {
            Ear::Left => (tone, quiet),
            Ear::Right => (quiet, tone),
        };
        out.extend(l);
        out.extend(r);
    }
    out
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// Someone who hears everything at or above these levels.
    fn take(seed: u64, left: [f64; 4], right: [f64; 4]) -> (Outcome, usize) {
        let mut c = HearingCheck::new(seed);
        let mut n = 0;
        while let Some(b) = c.beep() {
            let i = PITCHES.iter().position(|p| *p == b.hz).unwrap();
            let t = if b.ear == Ear::Left {
                left[i]
            } else {
                right[i]
            };
            c.answer(b.level_db.is_some_and(|l| l >= t));
            n += 1;
        }
        (c.outcome().unwrap().clone(), n)
    }

    fn done(left: [f64; 4], right: [f64; 4]) -> Hearing {
        match take(5, left, right).0 {
            Outcome::Done(h) => h,
            Outcome::Failed(p) => panic!("{p:?}"),
        }
    }

    #[test]
    fn finds_what_someone_can_hear_in_few_beeps() {
        let (l, r) = ([-58.0, -61.0, -57.0, -44.0], [-60.0, -55.0, -31.0, -20.0]);
        for seed in 0..20 {
            let (o, n) = take(seed, l, r);
            let Outcome::Done(h) = o else { panic!("{o:?}") };
            for (got, want) in h.left.iter().chain(&h.right).zip(l.iter().chain(&r)) {
                assert!((0.0..5.0).contains(&(got - want)), "{got} for {want}");
            }
            assert!(n < 85, "{n} beeps");
        }
    }

    #[test]
    fn small_differences_change_nothing_and_large_ones_a_little() {
        let same = done([-60.0, -60.0, -60.0, -50.0], [-55.0, -65.0, -60.0, -45.0]);
        assert_eq!(same.ears(), Ears::default());
        assert!(!same.large_difference());

        let weak = done([-60.0; 4], [-60.0, -60.0, -40.0, -20.0]);
        let e = weak.ears();
        assert!(e.left.is_empty());
        assert_eq!(e.right.len(), 2);
        assert!(e.right.iter().all(|b| (0.5..=MOST_DB).contains(&b.gain_db)));
        assert!(!weak.large_difference());
        assert!(done([-60.0; 4], [-60.0, -60.0, -30.0, -20.0]).large_difference());
    }

    #[test]
    fn lost_treble_leans_towards_treble_unless_the_headphone_explains_it() {
        let h = done([-60.0, -60.0, -40.0, -20.0], [-60.0, -60.0, -40.0, -20.0]);
        let (voices, treble) = h.lean(&Curve::flat());
        assert!(treble > 1.0 && voices < treble, "{voices} {treble}");
        // A headphone that plays little treble makes anyone need more level there.
        let dull = Curve::from_fn(|f| if f > 3000.0 { -20.0 } else { 0.0 });
        assert_eq!(h.lean(&dull), (0.0, 0.0));
        let normal = done([-60.0, -62.0, -62.0, -52.0], [-60.0, -62.0, -62.0, -52.0]);
        assert_eq!(normal.lean(&Curve::flat()), (0.0, 0.0));
    }

    #[test]
    fn a_wrong_volume_or_guessing_is_noticed() {
        let failed = |p| Outcome::Failed(p);
        assert_eq!(take(1, [-95.0; 4], [-95.0; 4]).0, failed(Problem::TooLoud));
        assert_eq!(take(1, [0.0; 4], [0.0; 4]).0, failed(Problem::TooQuiet));
        let mut guessed = 0;
        for seed in 0..50 {
            let mut c = HearingCheck::new(seed);
            let mut rng = Rng::new(seed);
            while let Some(b) = c.beep() {
                // Always "hears" silence, and half of the rest.
                c.answer(b.level_db.is_none() || (rng.unit() < 0.5));
            }
            guessed += usize::from(c.outcome() == Some(&failed(Problem::Guessing)));
        }
        assert!(guessed > 25, "{guessed}");
    }

    #[test]
    fn a_beep_is_in_one_ear_at_its_level() {
        let w = wav(&Beep {
            ear: Ear::Right,
            hz: 1000.0,
            level_db: Some(-20.0),
        });
        assert_eq!(&w[..4], b"RIFF");
        assert_eq!(
            u32::from_le_bytes([w[4], w[5], w[6], w[7]]) as usize + 8,
            w.len()
        );
        let sample = |b: &[u8]| i32::from_le_bytes([0, b[0], b[1], b[2]]) >> 8;
        let (mut left, mut right) = (0, 0);
        for f in w[44..].chunks(6) {
            left = left.max(sample(&f[..3]).abs());
            right = right.max(sample(&f[3..]).abs());
        }
        assert_eq!(left, 0);
        let db = 20.0 * (f64::from(right) / f64::from(1 << 23)).log10();
        assert!((db + 20.0).abs() < 0.1, "{db}");
        let silent = wav(&Beep {
            ear: Ear::Left,
            hz: 1000.0,
            level_db: None,
        });
        assert!(silent[44..].iter().all(|b| *b == 0));
    }
}
