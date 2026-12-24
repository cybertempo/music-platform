//! Peaking filters: their exact response, and fitting a few of them to a curve.
//!
//! Only peaking filters are used because that is the one EQ filter in the player's
//! Android build. A wide one near either end of the range does a shelf's job.

use std::f64::consts::PI;

use serde::{Deserialize, Serialize};

use crate::curve::{Curve, grid};

/// Filters are designed for this rate, YouTube Music's. At 44.1 kHz the response
/// differs by a fraction of a dB, and only above 10 kHz.
const SAMPLE_RATE: f64 = 48_000.0;
pub const MAX_BANDS: usize = 10;

const F_RANGE: (f64, f64) = (20.0, 16_000.0);
const Q_RANGE: (f64, f64) = (0.2, 5.0);
const GAIN_RANGE: (f64, f64) = (-18.0, 12.0);

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Band {
    pub hz: f64,
    pub q: f64,
    pub gain_db: f64,
}

impl Band {
    /// Gain in dB at `hz`: the same formula FFmpeg's `equalizer` uses.
    pub fn response_db(&self, hz: f64) -> f64 {
        let a = 10f64.powf(self.gain_db / 40.0);
        let w0 = 2.0 * PI * self.hz / SAMPLE_RATE;
        let alpha = w0.sin() / (2.0 * self.q);
        let c = -2.0 * w0.cos();
        let w = 2.0 * PI * hz / SAMPLE_RATE;
        let power = |b0: f64, b1: f64, b2: f64| {
            let re = b0 + b1 * w.cos() + b2 * (2.0 * w).cos();
            let im = b1 * w.sin() + b2 * (2.0 * w).sin();
            re * re + im * im
        };
        let num = power(1.0 + alpha * a, c, 1.0 - alpha * a);
        let den = power(1.0 + alpha / a, c, 1.0 - alpha / a);
        10.0 * (num / den).log10()
    }
}

/// The combined response of `bands`.
pub fn response(bands: &[Band]) -> Curve {
    Curve::from_fn(|hz| bands.iter().map(|b| b.response_db(hz)).sum())
}

/// How much an error at `hz` matters when fitting.
fn weight(hz: f64) -> f64 {
    match hz {
        f if f < 30.0 => 0.5,
        f if f > 10_000.0 => 0.4,
        _ => 1.0,
    }
}

/// Up to [`MAX_BANDS`] filters whose combined response follows `target`. Overall level
/// is ignored: the preamp sets it.
///
/// Adds the most useful filter, refines all of them together, and stops when another
/// one would no longer be audible.
pub fn fit(target: &Curve) -> Vec<Band> {
    const ENOUGH_DB: f64 = 0.25;
    let mut bands: Vec<Band> = Vec::new();
    let mut cost = error(target, &bands).1;
    while bands.len() < MAX_BANDS && rms(cost) > ENOUGH_DB {
        let (residual, _) = error(target, &bands);
        let Some(next) = best_single(&residual) else {
            break;
        };
        let mut tried = bands.clone();
        tried.push(next);
        refine(target, &mut tried, 25);
        let c = error(target, &tried).1;
        if rms(cost) - rms(c) < 0.03 {
            break;
        }
        bands = tried;
        cost = c;
    }
    refine(target, &mut bands, 80);
    bands.retain(|b| b.gain_db.abs() >= 0.1);
    for b in &mut bands {
        *b = Band {
            hz: (b.hz * 10.0).round() / 10.0,
            q: (b.q * 1000.0).round() / 1000.0,
            gain_db: (b.gain_db * 100.0).round() / 100.0,
        };
    }
    bands.sort_by(|a, b| a.hz.total_cmp(&b.hz));
    bands
}

fn rms(cost: f64) -> f64 {
    (cost / grid().iter().map(|f| weight(*f)).sum::<f64>()).sqrt()
}

/// What is left of `target` after `bands` (level removed), and its weighted cost.
fn error(target: &Curve, bands: &[Band]) -> (Vec<f64>, f64) {
    let mut r: Vec<f64> = grid()
        .iter()
        .zip(target.values())
        .map(|(f, t)| t - bands.iter().map(|b| b.response_db(*f)).sum::<f64>())
        .collect();
    let (mut sum, mut total) = (0.0, 0.0);
    for (f, v) in grid().iter().zip(&r) {
        sum += weight(*f) * v;
        total += weight(*f);
    }
    let level = sum / total;
    let mut cost = 0.0;
    for (f, v) in grid().iter().zip(&mut r) {
        *v -= level;
        cost += weight(*f) * *v * *v;
    }
    (r, cost)
}

/// The one filter that removes most of `residual`, from a coarse set of shapes.
fn best_single(residual: &[f64]) -> Option<Band> {
    const REF_DB: f64 = 6.0;
    static SHAPES: std::sync::OnceLock<Vec<(f64, f64, Vec<f64>)>> = std::sync::OnceLock::new();
    let shapes = SHAPES.get_or_init(|| {
        let mut out = Vec::new();
        for q in [0.3, 0.7, 1.4, 3.0] {
            for hz in grid().iter().step_by(6).filter(|f| **f <= F_RANGE.1) {
                let b = Band {
                    hz: *hz,
                    q,
                    gain_db: REF_DB,
                };
                out.push((
                    *hz,
                    q,
                    grid().iter().map(|f| b.response_db(*f) / REF_DB).collect(),
                ));
            }
        }
        out
    });
    let mut best: Option<(f64, Band)> = None;
    for (hz, q, shape) in shapes {
        let (mut xy, mut xx) = (0.0, 0.0);
        for ((f, s), r) in grid().iter().zip(shape).zip(residual) {
            xy += weight(*f) * s * r;
            xx += weight(*f) * s * s;
        }
        let saved = xy * xy / xx;
        if best.as_ref().is_none_or(|(s, _)| saved > *s) {
            let gain_db = (xy / xx).clamp(GAIN_RANGE.0, GAIN_RANGE.1);
            best = Some((
                saved,
                Band {
                    hz: *hz,
                    q: *q,
                    gain_db,
                },
            ));
        }
    }
    best.map(|(_, b)| b)
}

/// Levenberg–Marquardt over every filter's frequency, width and gain together.
fn refine(target: &Curve, bands: &mut Vec<Band>, steps: usize) {
    if bands.is_empty() {
        return;
    }
    let n = bands.len() * 3;
    let (mut r, mut cost) = error(target, bands);
    let mut damping = 1e-2;
    for _ in 0..steps {
        // Numeric Jacobian; each parameter touches only its own filter.
        let columns: Vec<Vec<f64>> = (0..n)
            .map(|p| {
                let b = bands[p / 3];
                let moved = nudge(b, p % 3, 1e-4);
                let mut col: Vec<f64> = grid()
                    .iter()
                    .map(|f| (moved.response_db(*f) - b.response_db(*f)) / 1e-4)
                    .collect();
                // The level is free, so only the shape of the change counts.
                let (s, w) = grid().iter().zip(&col).fold((0.0, 0.0), |(s, w), (f, c)| {
                    (s + weight(*f) * c, w + weight(*f))
                });
                col.iter_mut().for_each(|c| *c -= s / w);
                col
            })
            .collect();
        let dot = |a: &[f64], b: &[f64]| {
            grid()
                .iter()
                .zip(a)
                .zip(b)
                .map(|((f, a), b)| weight(*f) * a * b)
                .sum::<f64>()
        };
        let normal: Vec<Vec<f64>> = (0..n)
            .map(|i| (0..n).map(|j| dot(&columns[i], &columns[j])).collect())
            .collect();
        let rhs: Vec<f64> = (0..n).map(|i| dot(&columns[i], &r)).collect();

        let mut improved = false;
        for _ in 0..6 {
            let mut m = normal.clone();
            for (i, row) in m.iter_mut().enumerate() {
                row[i] += damping * (row[i] + 1e-3);
            }
            let Some(step) = solve(m, rhs.clone()) else {
                damping *= 10.0;
                continue;
            };
            let tried: Vec<Band> = bands
                .iter()
                .enumerate()
                .map(|(i, b)| (0..3).fold(*b, |b, k| nudge(b, k, step[i * 3 + k])))
                .collect();
            let (tr, tc) = error(target, &tried);
            if tc < cost {
                improved = cost - tc > cost * 1e-5;
                *bands = tried;
                r = tr;
                cost = tc;
                damping = (damping * 0.3).max(1e-9);
                break;
            }
            damping *= 5.0;
        }
        if !improved {
            break;
        }
    }
}

/// Moves one parameter: frequency and width in natural-log units, gain in dB.
fn nudge(b: Band, param: usize, by: f64) -> Band {
    // A wild step is clamped before `exp`, so it can't overflow.
    let factor = by.clamp(-1.0, 1.0).exp();
    match param {
        0 => Band {
            hz: (b.hz * factor).clamp(F_RANGE.0, F_RANGE.1),
            ..b
        },
        1 => Band {
            q: (b.q * factor).clamp(Q_RANGE.0, Q_RANGE.1),
            ..b
        },
        _ => Band {
            gain_db: (b.gain_db + by).clamp(GAIN_RANGE.0, GAIN_RANGE.1),
            ..b
        },
    }
}

/// Gaussian elimination with partial pivoting.
fn solve(mut m: Vec<Vec<f64>>, mut y: Vec<f64>) -> Option<Vec<f64>> {
    let n = y.len();
    for i in 0..n {
        let pivot = (i..n).max_by(|a, b| m[*a][i].abs().total_cmp(&m[*b][i].abs()))?;
        if m[pivot][i].abs() < 1e-12 {
            return None;
        }
        m.swap(i, pivot);
        y.swap(i, pivot);
        let (done, below) = m.split_at_mut(i + 1);
        let pivot_row = &done[i];
        for (offset, row) in below.iter_mut().enumerate() {
            let k = row[i] / pivot_row[i];
            for (v, p) in row.iter_mut().zip(pivot_row).skip(i) {
                *v -= k * p;
            }
            y[i + 1 + offset] -= k * y[i];
        }
    }
    for i in (0..n).rev() {
        let rest: f64 = (i + 1..n).map(|j| m[i][j] * y[j]).sum();
        y[i] = (y[i] - rest) / m[i][i];
    }
    y.iter().all(|v| v.is_finite()).then_some(y)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_band_peaks_at_its_frequency_with_its_gain() {
        let b = Band {
            hz: 1000.0,
            q: 1.4,
            gain_db: 5.0,
        };
        assert!((b.response_db(1000.0) - 5.0).abs() < 1e-9);
        assert!(b.response_db(20.0).abs() < 0.05);
    }

    #[test]
    fn fits_a_known_mix_of_filters() {
        let truth = [
            Band {
                hz: 60.0,
                q: 0.6,
                gain_db: 5.0,
            },
            Band {
                hz: 400.0,
                q: 1.2,
                gain_db: -3.0,
            },
            Band {
                hz: 3000.0,
                q: 2.0,
                gain_db: 4.0,
            },
        ];
        let want = response(&truth);
        let got = fit(&want);
        let left = want.zip(&response(&got), |a, b| a - b).unevenness_db();
        assert!(left < 0.3, "left {left} dB with {got:?}");
    }

    #[test]
    fn nothing_to_correct_needs_no_filters() {
        assert!(fit(&Curve::from_fn(|_| 3.0)).is_empty());
    }

    #[test]
    fn a_shelf_shape_is_reachable_with_peaking_filters() {
        let shelf = Curve::from_fn(|f| 6.0 / (1.0 + (f / 105.0).powi(2)));
        let got = fit(&shelf);
        let left = shelf.zip(&response(&got), |a, b| a - b).unevenness_db();
        assert!(left < 0.4, "left {left} dB with {got:?}");
    }
}
