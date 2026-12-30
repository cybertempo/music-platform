//! How much a set of filters can raise a song's highest peak.
//!
//! A filter's gain only bounds a steady tone. Filters also shift the parts of a sound in
//! time, so a loud, limited master can peak higher than any one frequency was raised,
//! even when bands are only turned *down*. The sum of the impulse response's sizes
//! bounds every possible signal. It makes music 1 to 3 dB quieter than the tone's bound
//! would, but limited, bass-heavy sound comes within 1 dB of it (see the tests), and
//! Android's player has no limiter to catch what would go over.

use std::f64::consts::PI;

use music_tuning::peq::Band;

/// For rounding, here and in the player.
const SPARE_DB: f64 = 0.2;
/// Songs come at one of these. Higher rates behave like 48 kHz.
const SAMPLE_RATES: [f64; 2] = [44_100.0, 48_000.0];
/// 0.34 s or more: the lowest band has long stopped ringing.
const SAMPLES: usize = 16_384;

/// How far to turn down, in dB, so that `bands` can't push a song past full scale.
/// Rounded up to a tenth, the way it is shown.
pub fn headroom_db(bands: &[Band]) -> f64 {
    if bands.is_empty() {
        return 0.0;
    }
    let bound = SAMPLE_RATES
        .iter()
        .map(|rate| bound_db(bands, *rate))
        .fold(0.0, f64::max);
    ((bound + SPARE_DB) * 10.0).ceil() / 10.0
}

/// The most any signal's peak can rise.
fn bound_db(bands: &[Band], rate: f64) -> f64 {
    let mut signal = vec![0.0; SAMPLES];
    signal[0] = 1.0;
    for b in bands {
        run(b, rate, &mut signal);
    }
    20.0 * signal.iter().map(|v| v.abs()).sum::<f64>().log10()
}

/// The peaking filter of FFmpeg's `equalizer`.
fn run(b: &Band, rate: f64, signal: &mut [f64]) {
    let a = 10f64.powf(b.gain_db / 40.0);
    let w0 = 2.0 * PI * b.hz / rate;
    let alpha = w0.sin() / (2.0 * b.q);
    let a0 = 1.0 + alpha / a;
    let (b0, b2) = ((1.0 + alpha * a) / a0, (1.0 - alpha * a) / a0);
    // b1 and a1 are the same in a peaking filter.
    let (b1, a2) = (-2.0 * w0.cos() / a0, (1.0 - alpha / a) / a0);
    let (mut x1, mut x2, mut y1, mut y2) = (0.0, 0.0, 0.0, 0.0);
    for s in signal {
        let x = *s;
        let y = b0 * x + b1 * x1 + b2 * x2 - b1 * y1 - a2 * y2;
        (x2, x1, y2, y1) = (x1, x, y1, y);
        *s = y;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BANDS_HZ, Gains, PRESETS, Q};

    fn bands(gains: Gains) -> Vec<Band> {
        let all = BANDS_HZ.iter().zip(gains);
        all.map(|(hz, gain_db)| Band {
            hz: *hz,
            q: Q,
            gain_db,
        })
        .collect()
    }

    /// Bass-heavy noise pushed so far into a limiter that much of it sits at full
    /// scale: harsher than any real master.
    fn loud_master(rate: f64) -> Vec<f64> {
        let (mut seed, mut low, mut mid) = (1u64, 0.0, 0.0);
        let slow = |hz: f64| 1.0 - (-2.0 * PI * hz / rate).exp();
        let (k_low, k_mid) = (slow(80.0), slow(1500.0));
        (0..(rate * 3.0) as usize)
            .map(|_| {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                let white = seed as f64 / u64::MAX as f64 * 2.0 - 1.0;
                low += k_low * (white - low);
                mid += k_mid * (white - mid);
                (white * 0.3 + mid * 2.0 + low * 25.0).clamp(-1.0, 1.0)
            })
            .collect()
    }

    #[test]
    fn no_curve_can_push_a_loud_song_past_full_scale() {
        let mut curves: Vec<Gains> = PRESETS.iter().map(|(_, g)| *g).collect();
        for i in 0..BANDS_HZ.len() {
            for gain in [-12.0, 12.0] {
                let mut one = [0.0; 10];
                one[i] = gain;
                curves.push(one);
            }
        }
        curves.push([12.0; 10]);
        curves.push([-12.0; 10]);
        curves.push([12.0, 10.0, 6.0, 0.0, -4.0, -4.0, 0.0, 6.0, 10.0, 12.0]);
        curves.push([
            12.0, -12.0, 12.0, -12.0, 12.0, -12.0, 12.0, -12.0, 12.0, -12.0,
        ]);
        for rate in SAMPLE_RATES {
            let song = loud_master(rate);
            let limited = song.iter().filter(|v| v.abs() == 1.0).count();
            assert!(limited * 20 > song.len(), "the test song isn't loud");
            for gains in &curves {
                let bands = bands(*gains);
                let mut out = song.clone();
                bands.iter().for_each(|b| run(b, rate, &mut out));
                let peak = 20.0 * out.iter().fold(0.0, |m: f64, v| m.max(v.abs())).log10();
                let room = headroom_db(&bands);
                assert!(
                    peak <= room,
                    "{gains:?}: {peak:.2} dB with {room} dB of room"
                );
            }
        }
    }

    #[test]
    fn a_boost_costs_little_more_level_than_it_adds() {
        let mut one = [0.0; 10];
        one[1] = 6.0;
        assert!((6.0..=8.0).contains(&headroom_db(&bands(one))));
        assert_eq!(headroom_db(&[]), 0.0);
    }
}
