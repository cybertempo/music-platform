//! Running mode: match step cadence (steps per minute) to track tempo.
//! Pure logic; the step sensor lives in Dart/Kotlin and only sends SPM numbers.

/// The tempo multiple (0.5, 1 or 2) at which `bpm` best matches `spm`, and the
/// relative error. 170 SPM matches an 85 BPM track at 2x.
pub fn tempo_match(spm: f32, bpm: f32) -> Option<(f32, f32)> {
    if !(spm > 0.0 && bpm > 0.0 && spm.is_finite() && bpm.is_finite()) {
        return None;
    }
    [0.5_f32, 1.0, 2.0]
        .into_iter()
        .map(|m| (m, ((bpm * m) - spm).abs() / spm))
        .min_by(|a, b| a.1.total_cmp(&b.1))
}

/// Whether a track fits the cadence within `tolerance` (e.g. 0.04 = ±4%).
pub fn matches(spm: f32, bpm: f32, tolerance: f32) -> bool {
    tempo_match(spm, bpm).is_some_and(|(_, err)| err <= tolerance)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_and_double_tempo() {
        assert!(matches(170.0, 85.0, 0.02));
        assert!(matches(170.0, 172.0, 0.02));
        assert!(matches(90.0, 180.0, 0.02));
        assert!(!matches(170.0, 120.0, 0.04));
        assert_eq!(tempo_match(170.0, 85.0).unwrap().0, 2.0);
        assert!(tempo_match(0.0, 120.0).is_none());
        assert!(tempo_match(170.0, f32::NAN).is_none());
    }
}
