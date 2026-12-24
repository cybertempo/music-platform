//! Finds the sound a listener likes, by ear.
//!
//! They compare two versions of the music at a time and pick the better one, or "no
//! difference". The method follows the research on tuning by preference (Nielsen et
//! al. 2015, and Harman's work on what listeners like):
//!
//! - **Four broad controls** cover most of how headphones, and tastes, differ.
//! - **It starts from what is likely** ([`Start`]) and keeps a probability for every
//!   sound the listener might like best, not one guess.
//! - **It expects mistakes.** People contradict themselves, so an answer shifts the
//!   odds and never rules anything out. Someone who answers at random ends near the
//!   starting point.
//! - **Each comparison is the one expected to teach it most,** and it stops when more
//!   would change little.
//! - **It is blind and fair.** Sides are shuffled and equally loud, and the result must
//!   beat the original in a best of three, or nothing changes.
//!
//! This is what a listener likes on this device. It isn't a measurement.

use serde::{Deserialize, Serialize};

use crate::curve::Curve;
use crate::peq::{Band, response};
use crate::rng::Rng;
use crate::tune::Tuning;

/// How many controls there are.
pub const N: usize = 4;
/// A gain in dB for each control, in the order of [`CONTROLS`].
pub type Gains = [f64; N];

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
    Warmth,
    Voices,
    Treble,
    /// The result against the original.
    Final,
}

/// The controls: what each is called, and its filter. Together they describe about 80%
/// of how 500 in-ears in AutoEq differ from neutral, and 70% for 400 over-ears.
const CONTROLS: [(Focus, f64, f64); N] = [
    (Focus::Bass, 50.0, 0.6),
    (Focus::Warmth, 250.0, 0.7),
    (Focus::Voices, 3000.0, 0.8),
    (Focus::Treble, 8000.0, 0.8),
];
/// How far a control goes.
const REACH: (f64, f64) = (-9.0, 6.0);

/// The most comparisons used to search, and the fewest before stopping early.
const MAX_SEARCH: usize = 16;
const MIN_SEARCH: usize = 8;
/// Close enough to stop, as the expected distance in dB from the listener's favourite.
const CLOSE_ENOUGH_DB: f64 = 1.0;
/// Final comparisons with the original; the first to win two takes it.
const FINALS: usize = 3;
/// The most comparisons a test takes.
pub const ROUNDS: usize = MAX_SEARCH + FINALS;

/// Below this nothing changes audibly.
const INAUDIBLE_DB: f64 = 0.4;
/// The share of answers that are slips.
const SLIP: f64 = 0.06;

/// Where a listener's favourite probably is, before the first answer.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Start {
    middle: Gains,
    spread: Gains,
    /// How much the controls move together.
    linked: f64,
}

impl Start {
    /// For a device nobody measured: its own faults are unknown, so search widely. The
    /// numbers are how 900 measured headphones differ from neutral, plus taste.
    pub fn unknown_device() -> Self {
        Self {
            middle: [0.0, -1.5, 0.0, 0.0],
            spread: [5.5, 3.5, 4.0, 4.5],
            linked: 0.4,
        }
    }

    /// For a device already corrected: only taste is left. In Harman's studies most
    /// people like the same target, 15% want 4 to 6 dB more bass and 21% want 2 dB
    /// less; treble differs by a dB or two.
    pub fn taste() -> Self {
        Self {
            middle: [0.0; N],
            spread: [2.5, 1.5, 1.6, 2.0],
            linked: 0.0,
        }
    }

    /// Starts nearer to what a hearing check suggests. Only the start: hearing tests
    /// predict little of what people choose.
    pub fn leaning(mut self, voices_db: f64, treble_db: f64) -> Self {
        self.middle[2] += voices_db;
        self.middle[3] += treble_db;
        self
    }

    fn sample(&self, rng: &mut Rng) -> Gains {
        let common = rng.normal() * self.linked.sqrt();
        let own = (1.0 - self.linked).sqrt();
        std::array::from_fn(|i| self.middle[i] + self.spread[i] * (common + own * rng.normal()))
    }

    /// Log-probability of `g`, up to a constant.
    fn log_prior(&self, g: &Gains) -> f64 {
        // Inverse of a matrix with 1 on the diagonal and `linked` elsewhere.
        let z: Gains = std::array::from_fn(|i| (g[i] - self.middle[i]) / self.spread[i]);
        let (own, r) = (1.0 - self.linked, self.linked);
        let sum: f64 = z.iter().sum();
        let squares: f64 = z.iter().map(|v| v * v).sum();
        -0.5 / own * (squares - r / (own + r * N as f64) * sum * sum)
    }
}

/// How different two settings sound, in dB: [`Curve::unevenness_db`] of the difference
/// between their responses, worked out once because it is needed millions of times.
fn distance(a: &Gains, b: &Gains) -> f64 {
    static METRIC: std::sync::OnceLock<[[f64; N]; N]> = std::sync::OnceLock::new();
    let m = METRIC.get_or_init(|| {
        let one = |i: usize| response(&[band(i, 1.0)]);
        let both = |i: usize, j: usize| one(i).zip(&one(j), |a, b| a + b).unevenness_db();
        std::array::from_fn(|i| {
            std::array::from_fn(|j| {
                let (x, y) = (one(i).unevenness_db(), one(j).unevenness_db());
                (both(i, j).powi(2) - x * x - y * y) / 2.0
            })
        })
    });
    let d: Gains = std::array::from_fn(|i| a[i] - b[i]);
    let mut sum = 0.0;
    for i in 0..N {
        for j in 0..N {
            sum += d[i] * m[i][j] * d[j];
        }
    }
    sum.max(0.0).sqrt()
}

fn band(control: usize, gain_db: f64) -> Band {
    let (_, hz, q) = CONTROLS[control];
    Band { hz, q, gain_db }
}

/// The filters of a setting.
pub(crate) fn bands(g: &Gains) -> Vec<Band> {
    (0..N)
        .filter(|&i| g[i].abs() >= 0.25)
        .map(|i| band(i, (g[i] * 10.0).round() / 10.0))
        .collect()
}

/// The response of a setting, to add to a target.
pub fn curve(g: &Gains) -> Curve {
    response(&bands(g))
}

fn reachable(g: Gains) -> Gains {
    g.map(|v| v.clamp(REACH.0, REACH.1))
}

/// One idea of the listener: what they like best, and how finely they can tell.
#[derive(Clone, Copy)]
struct Idea {
    likes: Gains,
    /// ln of the difference in dB that they notice about two times in three.
    ln_blur: f64,
}

impl Idea {
    /// The chances they answer "first", "second" and "same".
    fn answers(&self, first: &Gains, second: &Gains) -> [f64; 3] {
        let blur = self.ln_blur.exp();
        // Positive when the first is closer to what they like.
        let better = distance(second, &self.likes) - distance(first, &self.likes);
        let a = normal_cdf(better / blur - 0.4);
        let b = normal_cdf(-better / blur - 0.4);
        let slip = |p: f64| SLIP / 3.0 + (1.0 - SLIP) * p;
        [slip(a), slip(b), slip((1.0 - a - b).max(0.0))]
    }
}

/// Which version won, whatever side it was on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pick {
    First,
    Second,
    Neither,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Asked {
    control: usize,
    first: Gains,
    second: Gains,
    pick: Pick,
}

/// Everything believed about the listener so far: many ideas, each as likely as the
/// others.
struct Belief(Vec<Idea>);

const IDEAS: usize = 1500;

impl Belief {
    /// What the answers say. Always the same for the same seed and answers.
    fn from(start: &Start, asked: &[Asked], seed: u64) -> Self {
        let mut rng = Rng::new(seed ^ 0x1D3A_5000);
        let mut ideas: Vec<Idea> = (0..IDEAS)
            .map(|_| Idea {
                likes: start.sample(&mut rng),
                ln_blur: BLUR.0 + BLUR.1 * rng.normal(),
            })
            .collect();
        for n in 1..=asked.len() {
            let weights: Vec<f64> = ideas.iter().map(|i| chance(i, &asked[n - 1])).collect();
            ideas = resample(&ideas, &weights, &mut rng);
            // Copies of the same idea are moved apart, to places as likely.
            let step = spread(&ideas).map(|s| s * 0.6 + 0.02);
            for idea in &mut ideas {
                let mut now = log_likely(start, &asked[..n], idea);
                for _ in 0..3 {
                    let mut to = *idea;
                    for (v, s) in to.likes.iter_mut().zip(step) {
                        *v += s * rng.normal();
                    }
                    to.ln_blur += 0.25 * rng.normal();
                    let there = log_likely(start, &asked[..n], &to);
                    if rng.unit().ln() < there - now {
                        (*idea, now) = (to, there);
                    }
                }
            }
        }
        Self(ideas)
    }

    fn middle(&self) -> Gains {
        let n = self.0.len() as f64;
        std::array::from_fn(|c| self.0.iter().map(|i| i.likes[c]).sum::<f64>() / n)
    }

    /// How far off the middle probably still is, in dB.
    fn doubt_db(&self) -> f64 {
        let m = self.middle();
        self.0.iter().map(|i| distance(&i.likes, &m)).sum::<f64>() / self.0.len() as f64
    }

    /// The comparison expected to teach the most: one where the ideas disagree about
    /// the answer, though each is sure of its own. Only one control differs, so there
    /// is one thing to listen for.
    fn next(&self, rng: &mut Rng) -> (usize, Gains, Gains) {
        let some: Vec<&Idea> = self.0.iter().step_by(4).collect();
        let (middle, spread) = (self.middle(), spread(&self.0));
        let mut best = (f64::NEG_INFINITY, (0, middle, middle));
        for control in 0..N {
            for shift in [-0.8, 0.0, 0.8] {
                for apart in [3.0, 5.0, 8.0, 11.0] {
                    let at = middle[control] + shift * spread[control];
                    let mut low = reachable(middle);
                    let mut high = low;
                    low[control] = (at - apart / 2.0).clamp(REACH.0, REACH.1 - 1.5);
                    high[control] = (at + apart / 2.0).clamp(REACH.0 + 1.5, REACH.1);
                    let mut all = [0.0; 3];
                    let mut sure = 0.0;
                    for i in &some {
                        let p = i.answers(&low, &high);
                        for (sum, p) in all.iter_mut().zip(p) {
                            *sum += p / some.len() as f64;
                        }
                        sure += entropy(&p) / some.len() as f64;
                    }
                    // A touch of chance, so that repeating the test isn't the same test.
                    let gain = entropy(&all) - sure + 0.003 * rng.unit();
                    if gain > best.0 {
                        best = (gain, (control, low, high));
                    }
                }
            }
        }
        best.1
    }
}

/// Mean and spread of ln(blur): most people reliably hear a difference of 1 dB across
/// the range, some much less, some only 2 or 3.
const BLUR: (f64, f64) = (0.0, 0.5);

fn chance(i: &Idea, a: &Asked) -> f64 {
    let [first, second, same] = i.answers(&a.first, &a.second);
    match a.pick {
        Pick::First => first,
        Pick::Second => second,
        Pick::Neither => same,
    }
}

fn log_likely(start: &Start, asked: &[Asked], i: &Idea) -> f64 {
    let blur = (i.ln_blur - BLUR.0) / BLUR.1;
    let answers: f64 = asked.iter().map(|a| chance(i, a).ln()).sum();
    start.log_prior(&i.likes) - blur * blur / 2.0 + answers
}

fn spread(ideas: &[Idea]) -> Gains {
    let n = ideas.len() as f64;
    std::array::from_fn(|c| {
        let mean = ideas.iter().map(|i| i.likes[c]).sum::<f64>() / n;
        (ideas
            .iter()
            .map(|i| (i.likes[c] - mean).powi(2))
            .sum::<f64>()
            / n)
            .sqrt()
    })
}

/// Draws ideas in proportion to their weight, evenly.
fn resample(ideas: &[Idea], weights: &[f64], rng: &mut Rng) -> Vec<Idea> {
    let step = weights.iter().sum::<f64>() / ideas.len() as f64;
    let mut at = step * rng.unit();
    let mut out = Vec::with_capacity(ideas.len());
    let mut reached = 0.0;
    for (idea, w) in ideas.iter().zip(weights) {
        reached += w;
        while at < reached && out.len() < ideas.len() {
            out.push(*idea);
            at += step;
        }
    }
    // Rounding can leave the last draw just past the end.
    while out.len() < ideas.len() {
        out.push(ideas[ideas.len() - 1]);
    }
    out
}

fn entropy(p: &[f64; 3]) -> f64 {
    -p.iter()
        .filter(|p| **p > 0.0)
        .map(|p| p * p.ln())
        .sum::<f64>()
}

/// The normal distribution's CDF (Abramowitz and Stegun 7.1.26, within 2e-7).
fn normal_cdf(x: f64) -> f64 {
    let z = x.abs() / std::f64::consts::SQRT_2;
    let t = 1.0 / (1.0 + 0.327_591_1 * z);
    let poly = t
        * (0.254_829_592
            + t * (-0.284_496_736
                + t * (1.421_413_741 + t * (-1.453_152_027 + t * 1.061_405_429))));
    let tail = poly * (-z * z).exp() / 2.0;
    if x < 0.0 { tail } else { 1.0 - tail }
}

/// Two versions to compare.
#[derive(Debug, Clone, PartialEq)]
pub struct Question {
    /// Comparisons already answered.
    pub round: usize,
    pub focus: Focus,
    pub a: Gains,
    pub b: Gains,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    /// The listener preferred this over the original.
    Better(Gains),
    /// The original won or nobody could tell: leave the sound alone.
    KeepOriginal,
}

/// A test in progress. Everything follows from the answers, so undo is dropping the
/// last one.
pub struct ListeningTest {
    seed: u64,
    start: Start,
    asked: Vec<Asked>,
    /// Who won each final comparison.
    finals: Vec<Pick>,
    /// The search is over and this is what it found.
    found: Option<Gains>,
    /// The comparison being asked, while searching.
    next: (usize, Gains, Gains),
}

impl ListeningTest {
    pub fn new(start: Start, seed: u64) -> Self {
        let mut t = Self {
            seed,
            start,
            asked: Vec::new(),
            finals: Vec::new(),
            found: None,
            next: (0, [0.0; N], [0.0; N]),
        };
        t.think();
        t
    }

    pub fn answer(&mut self, answer: Answer) {
        let pick = match (answer, self.swapped()) {
            (Answer::Same, _) => Pick::Neither,
            (Answer::A, false) | (Answer::B, true) => Pick::First,
            (Answer::B, false) | (Answer::A, true) => Pick::Second,
        };
        if self.outcome().is_some() {
            return;
        }
        if self.found.is_some() {
            self.finals.push(pick);
            return;
        }
        let (control, first, second) = self.next;
        self.asked.push(Asked {
            control,
            first,
            second,
            pick,
        });
        self.think();
    }

    pub fn undo(&mut self) {
        if self.finals.pop().is_some() {
            return;
        }
        if let Some(last) = self.asked.pop() {
            self.found = None;
            self.next = (last.control, last.first, last.second);
        }
    }

    /// Updates what is believed, then picks the next comparison or ends the search.
    fn think(&mut self) {
        let belief = Belief::from(&self.start, &self.asked, self.seed);
        let n = self.asked.len();
        if n >= MAX_SEARCH || (n >= MIN_SEARCH && belief.doubt_db() < CLOSE_ENOUGH_DB) {
            self.found = Some(reachable(belief.middle()));
        } else {
            self.next = belief.next(&mut Rng::new(self.seed.wrapping_add(n as u64)));
        }
    }

    /// The next comparison, or `None` when the test is finished.
    pub fn question(&self) -> Option<Question> {
        if self.outcome().is_some() {
            return None;
        }
        let (focus, first, second) = match self.found {
            Some(found) => (Focus::Final, [0.0; N], found),
            None => (CONTROLS[self.next.0].0, self.next.1, self.next.2),
        };
        let (a, b) = if self.swapped() {
            (second, first)
        } else {
            (first, second)
        };
        Some(Question {
            round: self.asked.len() + self.finals.len(),
            focus,
            a,
            b,
        })
    }

    /// The result once there is one.
    pub fn outcome(&self) -> Option<Outcome> {
        let found = self.found?;
        if distance(&found, &[0.0; N]) < INAUDIBLE_DB {
            return Some(Outcome::KeepOriginal);
        }
        let won = |p: Pick| self.finals.iter().filter(|f| **f == p).count();
        let need = FINALS / 2 + 1;
        if won(Pick::Second) >= need {
            Some(Outcome::Better(found))
        } else if self.finals.len() - won(Pick::Second) >= need {
            Some(Outcome::KeepOriginal)
        } else {
            None
        }
    }

    /// Whether this round's versions trade sides.
    fn swapped(&self) -> bool {
        let round = (self.asked.len() + self.finals.len()) as u64;
        Rng::new(self.seed ^ round.wrapping_mul(0xA24B_AED4_963E_E407)).unit() < 0.5
    }
}

/// A listening-test result as filters.
pub fn tuning(g: &Gains) -> Tuning {
    Tuning::from_bands(bands(g))
}

/// The error of an unmeasured device as the listening test implies it. The listener
/// added what the device lacks plus their own `taste`; without a known taste, all of it
/// is put down to the device.
pub fn implied_error(liked: &Tuning, taste: Option<&Curve>) -> Curve {
    let added = liked.response();
    match taste {
        Some(t) => t.zip(&added, |t, a| t - a),
        None => added.map(|g| -g),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// Someone who always picks what is closer to `likes`.
    fn take(start: Start, seed: u64, likes: &Gains) -> ListeningTest {
        let mut t = ListeningTest::new(start, seed);
        while let Some(q) = t.question() {
            let (a, b) = (distance(&q.a, likes), distance(&q.b, likes));
            t.answer(if (a - b).abs() < 0.1 {
                Answer::Same
            } else if a < b {
                Answer::A
            } else {
                Answer::B
            });
        }
        t
    }

    #[test]
    fn the_quick_distance_is_the_real_one() {
        let (a, b) = ([3.0, -2.0, 4.0, 1.0], [-1.0, 0.0, 2.0, -3.0]);
        let exact = curve(&a).zip(&curve(&b), |x, y| x - y).unevenness_db();
        assert!((distance(&a, &b) - exact).abs() < 0.1 * exact);
    }

    #[test]
    fn a_consistent_listener_ends_near_what_they_like() {
        let likes = [4.0, -1.0, -3.0, 2.0];
        let before = distance(&likes, &[0.0; N]);
        for seed in 0..8 {
            let t = take(Start::unknown_device(), seed, &likes);
            let Some(Outcome::Better(g)) = t.outcome() else {
                panic!("seed {seed}: no result");
            };
            let left = distance(&g, &likes);
            assert!(left < before * 0.6, "seed {seed}: {before} dB → {left} dB");
            assert!(t.asked.len() + t.finals.len() <= ROUNDS);
        }
    }

    #[test]
    fn hearing_no_difference_changes_little_and_applies_nothing() {
        for start in [Start::unknown_device(), Start::taste()] {
            let mut t = ListeningTest::new(start, 1);
            while t.question().is_some() {
                t.answer(Answer::Same);
            }
            assert_eq!(t.outcome(), Some(Outcome::KeepOriginal));
        }
    }

    #[test]
    fn the_original_wins_unless_the_result_beats_it_twice() {
        let mut t = take(Start::taste(), 3, &[5.0, 0.0, 0.0, 2.0]);
        assert!(matches!(t.outcome(), Some(Outcome::Better(_))));
        while !t.finals.is_empty() {
            t.undo();
        }
        let mut finals = 0;
        while let Some(q) = t.question() {
            assert_eq!(q.focus, Focus::Final);
            let original = if q.a == [0.0; N] {
                Answer::A
            } else {
                Answer::B
            };
            let result = if original == Answer::A {
                Answer::B
            } else {
                Answer::A
            };
            t.answer(if finals == 0 { result } else { original });
            finals += 1;
        }
        assert_eq!((finals, t.outcome()), (3, Some(Outcome::KeepOriginal)));
    }

    #[test]
    fn undo_asks_the_same_question_again() {
        let mut t = ListeningTest::new(Start::taste(), 9);
        t.answer(Answer::A);
        let q = t.question();
        t.answer(Answer::B);
        assert_ne!(t.question(), q);
        t.undo();
        assert_eq!(t.question(), q);
        assert!(t.outcome().is_none());
        // Nothing left to undo is fine.
        t.undo();
        t.undo();
        assert_eq!(t.question().unwrap().round, 0);
    }

    #[test]
    fn every_question_differs_audibly_in_one_thing_and_stays_in_reach() {
        for seed in 0..12u64 {
            let mut t = ListeningTest::new(Start::unknown_device(), seed);
            let mut rng = Rng::new(seed);
            while let Some(q) = t.question() {
                if q.focus != Focus::Final {
                    assert_eq!((0..N).filter(|i| q.a[*i] != q.b[*i]).count(), 1);
                    assert!(distance(&q.a, &q.b) > 0.3, "{q:?}");
                }
                for g in q.a.iter().chain(&q.b) {
                    assert!((REACH.0..=REACH.1).contains(g), "{q:?}");
                }
                t.answer([Answer::A, Answer::B, Answer::Same][(rng.unit() * 3.0) as usize]);
            }
        }
    }

    #[test]
    fn sides_are_shuffled() {
        let t = |s| ListeningTest {
            seed: s,
            start: Start::taste(),
            asked: Vec::new(),
            finals: Vec::new(),
            found: None,
            next: (0, [0.0; N], [0.0; N]),
        };
        let n = (0..200).filter(|s| t(*s).swapped()).count();
        assert!((70..130).contains(&n), "{n} of 200");
    }
}
