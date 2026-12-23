//! A tuning by ear, for headphones and speakers nobody has measured.
//!
//! The listener compares two versions of the music at a time and picks the better one
//! (or "no difference"). Each part of the range is narrowed down in a few rounds, and
//! left alone once two versions sound the same. It
//! is blind: which side holds which version is shuffled, both play equally loud, and
//! the last round compares the result with the original. If the original wins, there is
//! nothing to apply.
//!
//! This finds what the listener likes on this device. It isn't a measurement, and
//! everything made from it is labelled an estimate.

use serde::{Deserialize, Serialize};

use crate::curve::Curve;
use crate::peq::{Band, response};
use crate::tune::Tuning;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Answer {
    A,
    B,
    Same,
}

/// What a round is about, so the UI can say what to listen for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Bass,
    Voices,
    Treble,
    Warmth,
    /// The result against the original.
    Final,
}

/// The parts of the range in the order they are asked, with the filter each one moves
/// and how far. Bass first: it is the easiest to hear and masks the most.
const PARTS: [(Focus, f64, f64, f64); 4] = [
    (Focus::Bass, 45.0, 0.5, 6.0),
    (Focus::Voices, 3000.0, 0.8, 5.0),
    (Focus::Treble, 9000.0, 0.7, 5.0),
    (Focus::Warmth, 250.0, 0.7, 5.0),
];
const ROUNDS_PER_PART: usize = 3;
/// The most comparisons a test takes.
pub const ROUNDS: usize = PARTS.len() * ROUNDS_PER_PART + 1;

/// Everything follows from the answers, so undo is dropping the last one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ListeningTest {
    seed: u64,
    answers: Vec<Answer>,
}

/// Which version won, whatever side it was on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pick {
    First,
    Second,
    Neither,
}

/// Where the answers so far lead.
struct Progress {
    round: usize,
    /// The gains still possible for each part.
    open: [(f64, f64); PARTS.len()],
    /// The answer to the last round.
    verdict: Option<Pick>,
}

/// Two versions to compare.
#[derive(Debug, Clone, PartialEq)]
pub struct Question {
    /// How far along the test is, from 0 to [`ROUNDS`] - 1. Skips ahead when a part is
    /// settled early.
    pub round: usize,
    pub focus: Focus,
    pub a: Tuning,
    pub b: Tuning,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    /// The listener preferred this over the original.
    Better(Tuning),
    /// The original won or nobody could tell: leave the sound alone.
    KeepOriginal,
}

impl ListeningTest {
    /// `seed` decides which version is on which side.
    pub fn new(seed: u64) -> Self {
        Self {
            seed,
            answers: Vec::new(),
        }
    }

    pub fn answer(&mut self, a: Answer) {
        if self.progress().round < ROUNDS {
            self.answers.push(a);
        }
    }

    pub fn undo(&mut self) {
        self.answers.pop();
    }

    /// The next comparison, or `None` when the test is finished.
    pub fn question(&self) -> Option<Question> {
        let Progress { round, open, .. } = self.progress();
        if round >= ROUNDS {
            return None;
        }
        let part = round / ROUNDS_PER_PART;
        let (focus, first, second) = match PARTS.get(part) {
            Some(&(focus, ..)) => {
                let (lo, hi) = open[part];
                let third = (hi - lo) / 3.0;
                let mut low = middles(&open);
                let mut high = low;
                low[part] = lo + third;
                high[part] = hi - third;
                (focus, tuning(&low), tuning(&high))
            }
            None => (Focus::Final, Tuning::default(), tuning(&middles(&open))),
        };
        let (a, b) = if self.swapped(round) {
            (second, first)
        } else {
            (first, second)
        };
        Some(Question { round, focus, a, b })
    }

    /// The result once every round is answered.
    pub fn outcome(&self) -> Option<Outcome> {
        let Progress { open, verdict, .. } = self.progress();
        let verdict = verdict?;
        let t = tuning(&middles(&open));
        // The original is the first version, before any swap.
        Some(if verdict == Pick::Second && !t.bands.is_empty() {
            Outcome::Better(t)
        } else {
            Outcome::KeepOriginal
        })
    }

    /// Replays the answers. Each one drops the third beyond the version that lost. "No
    /// difference" settles that part: closer versions would be harder still to tell
    /// apart.
    fn progress(&self) -> Progress {
        let mut p = Progress {
            round: 0,
            open: PARTS.map(|(.., reach)| (-reach, reach)),
            verdict: None,
        };
        for answer in &self.answers {
            let pick = match (answer, self.swapped(p.round)) {
                (Answer::Same, _) => Pick::Neither,
                (Answer::A, false) | (Answer::B, true) => Pick::First,
                (Answer::B, false) | (Answer::A, true) => Pick::Second,
            };
            let part = p.round / ROUNDS_PER_PART;
            let Some((lo, hi)) = p.open.get_mut(part) else {
                p.verdict = Some(pick);
                p.round = ROUNDS;
                break;
            };
            let third = (*hi - *lo) / 3.0;
            p.round += 1;
            match pick {
                Pick::First => *hi -= third,
                Pick::Second => *lo += third,
                Pick::Neither => p.round = (part + 1) * ROUNDS_PER_PART,
            }
        }
        // Every part settled where it started: there is nothing to compare at the end.
        if p.round == ROUNDS - 1 && tuning(&middles(&p.open)).bands.is_empty() {
            p.verdict = Some(Pick::Neither);
            p.round = ROUNDS;
        }
        p
    }

    fn swapped(&self, round: usize) -> bool {
        // SplitMix64: a well-mixed bit per round.
        let mut z = self
            .seed
            .wrapping_add((round as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15));
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        (z ^ (z >> 31)) & 1 == 1
    }
}

fn middles(open: &[(f64, f64); PARTS.len()]) -> [f64; PARTS.len()] {
    open.map(|(lo, hi)| (lo + hi) / 2.0)
}

fn tuning(gains: &[f64; PARTS.len()]) -> Tuning {
    Tuning::from_bands(
        PARTS
            .iter()
            .zip(gains)
            // Less than this isn't audible.
            .filter(|(_, g)| g.abs() >= 0.3)
            .map(|(&(_, hz, q, _), g)| Band {
                hz,
                q,
                gain_db: (g * 100.0).round() / 100.0,
            })
            .collect(),
    )
}

/// The device's error as the listening test implies it: what the listener added must
/// be what the device lacked. Rough, because taste and hearing are in there too.
pub fn implied_error(liked: &Tuning) -> Curve {
    response(&liked.bands).map(|g| -g)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// Someone who prefers whichever version is closer to `likes`.
    fn take(seed: u64, likes: &Curve) -> ListeningTest {
        let mut t = ListeningTest::new(seed);
        let miss = |x: &Tuning| x.response().zip(likes, |a, b| a - b).unevenness_db();
        while let Some(q) = t.question() {
            let (a, b) = (miss(&q.a), miss(&q.b));
            t.answer(if (a - b).abs() < 0.05 {
                Answer::Same
            } else if a < b {
                Answer::A
            } else {
                Answer::B
            });
        }
        t
    }

    fn likes() -> Curve {
        response(&[
            Band {
                hz: 45.0,
                q: 0.5,
                gain_db: 4.0,
            },
            Band {
                hz: 3000.0,
                q: 0.8,
                gain_db: -3.0,
            },
        ])
    }

    #[test]
    fn a_consistent_listener_ends_near_what_they_like() {
        for seed in 0..20 {
            let test = take(seed, &likes());
            let Some(Outcome::Better(t)) = test.outcome() else {
                panic!("seed {seed}: no result");
            };
            let before = likes().unevenness_db();
            let left = t.response().zip(&likes(), |a, b| a - b).unevenness_db();
            assert!(left < before / 2.0, "seed {seed}: {before} dB → {left} dB");
        }
    }

    #[test]
    fn hearing_no_difference_changes_nothing() {
        let mut t = ListeningTest::new(1);
        let mut asked = 0;
        while t.question().is_some() {
            t.answer(Answer::Same);
            asked += 1;
        }
        // One comparison per part, and no final round between two equal versions.
        assert_eq!(asked, PARTS.len());
        assert_eq!(t.outcome(), Some(Outcome::KeepOriginal));
    }

    #[test]
    fn the_original_wins_if_the_listener_picks_it() {
        let mut t = take(3, &likes());
        t.undo();
        let q = t.question().unwrap();
        assert_eq!(q.focus, Focus::Final);
        t.answer(if q.a.bands.is_empty() {
            Answer::A
        } else {
            Answer::B
        });
        assert_eq!(t.outcome(), Some(Outcome::KeepOriginal));
    }

    #[test]
    fn undo_asks_the_same_question_again() {
        let mut t = ListeningTest::new(9);
        t.answer(Answer::A);
        let q = t.question();
        t.answer(Answer::B);
        t.undo();
        assert_eq!(t.question(), q);
        assert!(t.outcome().is_none());
    }

    #[test]
    fn every_question_has_two_different_versions() {
        // All ways to answer the first rounds, then random-looking ones.
        for seed in 0..400u64 {
            let mut t = ListeningTest::new(seed);
            let mut n = seed;
            while let Some(q) = t.question() {
                assert_ne!(q.a, q.b, "seed {seed} round {}", q.round);
                t.answer([Answer::A, Answer::B, Answer::Same][(n % 3) as usize]);
                n = n / 3 + seed * 7 + 1;
            }
            assert!(t.outcome().is_some());
            let answered = t.clone();
            t.answer(Answer::A);
            assert_eq!(t, answered);
        }
    }

    #[test]
    fn sides_are_shuffled() {
        let sides: Vec<bool> = (0..64).map(|s| ListeningTest::new(s).swapped(0)).collect();
        let swapped = sides.iter().filter(|s| **s).count();
        assert!((16..48).contains(&swapped), "{swapped} of 64");
    }
}
