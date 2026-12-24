//! Warns when music has been loud for long enough to harm hearing.
//!
//! **An estimate.** No phone knows how loud a headphone is at the ear, so this assumes
//! one that reaches [`FULL_VOLUME_DB`] with loud music, the most the EU allows a phone
//! and its headphones to reach. Many are quieter, a few are louder. So the UI may say
//! "this may be too loud", but never "this is safe".
//!
//! Two warnings, following the WHO and ITU's safe listening standard (H.870):
//! - the level has been above the listener's limit for a minute. Not at once, because
//!   Android shows its own message the moment the volume goes up;
//! - a week's listening adds up to more than 40 hours at 80 dB. Every 3 dB more halves
//!   the time.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Assumed level at the ear with everything turned up.
pub const FULL_VOLUME_DB: f64 = 100.0;
pub const DEFAULT_LIMIT_DB: f64 = 85.0;
pub const LIMITS_DB: std::ops::RangeInclusive<f64> = 75.0..=100.0;

const WEEK_LEVEL_DB: f64 = 80.0;
const WEEK_HOURS: f64 = 40.0;
/// Quieter than this doesn't count towards the week.
const COUNTED_DB: f64 = 65.0;
/// How long the level has to stay above the limit.
const SUSTAINED_SECS: f64 = 60.0;
/// The same warning isn't repeated for this long.
const QUIET_SECS: i64 = 3600;
const DAY: i64 = 86_400;
/// A longer gap between two samples means the app was asleep, not that music played.
const MAX_SAMPLE_SECS: f64 = 60.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Warning {
    TooLoud,
    WeekUsedUp,
}

/// What is remembered between runs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Listening {
    pub on: bool,
    pub limit_db: f64,
    /// Hours at the week's level, by day since 1970.
    days: BTreeMap<i64, f64>,
    /// When the week was last warned about.
    week_warned: Option<i64>,
}

impl Default for Listening {
    fn default() -> Self {
        Self {
            on: true,
            limit_db: DEFAULT_LIMIT_DB,
            days: BTreeMap::new(),
            week_warned: None,
        }
    }
}

#[derive(Debug, Default)]
pub struct Safety {
    pub saved: Listening,
    /// Estimated level now; `None` when nothing plays or it doesn't go to the ears.
    pub level_db: Option<f64>,
    above_secs: f64,
    loud_warned: Option<i64>,
}

impl Safety {
    pub fn new(saved: Listening) -> Self {
        Self {
            saved,
            ..Self::default()
        }
    }

    /// The last `secs` seconds were played with the volume `volume_db` below full, by
    /// the phone and by the app's own filters together. `now` is Unix time.
    pub fn played(&mut self, now: i64, secs: f64, volume_db: f64) -> Option<Warning> {
        let secs = secs.clamp(0.0, MAX_SAMPLE_SECS);
        let level = FULL_VOLUME_DB + volume_db.min(0.0);
        self.level_db = Some(level);
        let today = now.div_euclid(DAY);
        self.saved
            .days
            .retain(|day, _| (today - 6..=today).contains(day));
        if level >= COUNTED_DB {
            *self.saved.days.entry(today).or_default() +=
                secs / 3600.0 * 10f64.powf((level - WEEK_LEVEL_DB) / 10.0);
        }
        // The clock may have been set back: then nothing was warned about "yet".
        let recently =
            |at: Option<i64>, gap: i64| at.is_some_and(|at| (0..gap).contains(&(now - at)));
        self.above_secs = if level > self.saved.limit_db {
            self.above_secs + secs
        } else {
            0.0
        };
        if !self.saved.on {
            return None;
        }
        if self.week_share() >= 1.0 && !recently(self.saved.week_warned, DAY) {
            self.saved.week_warned = Some(now);
            return Some(Warning::WeekUsedUp);
        }
        if self.above_secs >= SUSTAINED_SECS && !recently(self.loud_warned, QUIET_SECS) {
            self.loud_warned = Some(now);
            return Some(Warning::TooLoud);
        }
        None
    }

    /// Nothing plays, or not into the ears.
    pub fn stopped(&mut self) {
        self.level_db = None;
        self.above_secs = 0.0;
    }

    /// Changing the limit counts as a fresh start for its warning.
    pub fn set_limit(&mut self, db: f64) {
        self.saved.limit_db = if db.is_finite() {
            db.clamp(*LIMITS_DB.start(), *LIMITS_DB.end())
        } else {
            DEFAULT_LIMIT_DB
        };
        self.above_secs = 0.0;
        self.loud_warned = None;
    }

    /// The part of a week's safe listening used in the last seven days; over 1 is more.
    pub fn week_share(&self) -> f64 {
        self.saved.days.values().sum::<f64>() / WEEK_HOURS
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_700_000_000;

    /// Plays for `minutes`, sampled every 10 s. Returns the warnings.
    fn play(s: &mut Safety, from: i64, minutes: i64, volume_db: f64) -> Vec<Warning> {
        (0..minutes * 6)
            .filter_map(|i| s.played(from + i * 10, 10.0, volume_db))
            .collect()
    }

    #[test]
    fn warns_after_a_minute_above_the_limit_and_not_again_soon() {
        let mut s = Safety::default();
        assert!(play(&mut s, NOW, 30, -16.0).is_empty());
        assert!(s.played(NOW, 10.0, -10.0).is_none());
        assert_eq!(play(&mut s, NOW, 30, -10.0), [Warning::TooLoud]);
        // A short peak never warns.
        let mut s = Safety::default();
        for _ in 0..10 {
            assert!(s.played(NOW, 30.0, -10.0).is_none());
            s.played(NOW, 10.0, -30.0);
        }
    }

    #[test]
    fn a_week_adds_up_as_in_the_standard() {
        // 80 dB for 40 hours and 90 dB for 4 hours are both exactly one week.
        for (minutes, volume) in [(2400, -20.0), (240, -10.0)] {
            let mut s = Safety::default();
            s.set_limit(100.0);
            play(&mut s, NOW, minutes - 1, volume);
            assert!((s.week_share() - 1.0).abs() < 0.01, "{}", s.week_share());
            let later = NOW + minutes * 60;
            assert_eq!(play(&mut s, later, 10, volume), [Warning::WeekUsedUp]);
        }
    }

    #[test]
    fn old_days_and_quiet_music_dont_count() {
        let mut s = Safety::default();
        play(&mut s, NOW, 600, -40.0);
        assert_eq!(s.week_share(), 0.0);
        play(&mut s, NOW, 60, -10.0);
        assert!(s.week_share() > 0.2);
        s.played(NOW + 8 * DAY, 0.0, -40.0);
        assert_eq!(s.week_share(), 0.0);
    }

    #[test]
    fn off_means_no_warnings_but_the_week_still_counts() {
        let mut s = Safety::default();
        s.saved.on = false;
        assert!(play(&mut s, NOW, 300, 0.0).is_empty());
        assert!(s.week_share() > 1.0);
    }

    #[test]
    fn a_long_sleep_isnt_listening_and_limits_stay_sensible() {
        let mut s = Safety::default();
        s.played(NOW, 36_000.0, 0.0);
        assert!(s.week_share() < 0.05);
        s.set_limit(300.0);
        assert_eq!(s.saved.limit_db, 100.0);
        s.set_limit(f64::NAN);
        assert_eq!(s.saved.limit_db, DEFAULT_LIMIT_DB);
    }
}
