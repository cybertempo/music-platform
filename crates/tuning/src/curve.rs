//! Frequency curves in dB on one shared log-spaced grid, so curves from different
//! sources can be added and compared point by point.

/// Points per octave. Finer than any correction worth making by ear.
const PER_OCTAVE: f64 = 24.0;
const F_MIN: f64 = 20.0;
const F_MAX: f64 = 20_000.0;

/// The middle of the range, where level is compared: bass and treble differences
/// are what tuning changes, so they don't count towards "how loud".
const MID: std::ops::RangeInclusive<f64> = 200.0..=4000.0;
/// Where a match is judged. Below and above, measurements vary with the seal and
/// the measuring ear more than between headphones.
const JUDGED: std::ops::RangeInclusive<f64> = 40.0..=10_000.0;

/// The grid's frequencies in Hz.
pub fn grid() -> &'static [f64] {
    static GRID: std::sync::OnceLock<Vec<f64>> = std::sync::OnceLock::new();
    GRID.get_or_init(|| {
        let n = ((F_MAX / F_MIN).log2() * PER_OCTAVE).floor() as usize;
        (0..=n)
            .map(|i| F_MIN * 2f64.powf(i as f64 / PER_OCTAVE))
            .collect()
    })
}

/// Gain in dB at each frequency of [`grid`].
#[derive(Debug, Clone, PartialEq)]
pub struct Curve(Vec<f64>);

impl Curve {
    pub fn flat() -> Self {
        Self(vec![0.0; grid().len()])
    }

    pub fn from_fn(f: impl Fn(f64) -> f64) -> Self {
        Self(grid().iter().map(|&hz| f(hz)).collect())
    }

    /// Interpolates `(Hz, dB)` points; the ends are held. `None` if there are too few
    /// usable points to describe a headphone.
    pub fn from_points(points: &[(f64, f64)]) -> Option<Self> {
        let mut p: Vec<_> = points
            .iter()
            .copied()
            .filter(|(f, g)| f.is_finite() && *f > 0.0 && g.is_finite())
            .collect();
        p.sort_by(|a, b| a.0.total_cmp(&b.0));
        p.dedup_by(|a, b| a.0 == b.0);
        let (first, last) = (*p.first()?, *p.last()?);
        // Must reach from bass to treble, or the held ends would be invented.
        if p.len() < 20 || first.0 > 60.0 || last.0 < 8000.0 {
            return None;
        }
        Some(Self::from_fn(|hz| {
            let i = p.partition_point(|x| x.0 < hz);
            if i == 0 {
                return first.1;
            }
            let Some(&(f1, g1)) = p.get(i) else {
                return last.1;
            };
            let (f0, g0) = p[i - 1];
            g0 + (g1 - g0) * (hz / f0).ln() / (f1 / f0).ln()
        }))
    }

    pub fn values(&self) -> &[f64] {
        &self.0
    }

    pub fn zip(&self, other: &Self, f: impl Fn(f64, f64) -> f64) -> Self {
        Self(
            self.0
                .iter()
                .zip(&other.0)
                .map(|(a, b)| f(*a, *b))
                .collect(),
        )
    }

    pub fn map(&self, f: impl Fn(f64) -> f64) -> Self {
        Self(self.0.iter().map(|g| f(*g)).collect())
    }

    /// The same shape with the middle of the range centred on 0 dB.
    pub fn centred(&self) -> Self {
        let mid = mean(self.within(&MID));
        self.map(|g| g - mid)
    }

    /// The value at `hz` held for everything above it.
    pub fn held_above(&self, hz: f64) -> Self {
        let i = grid().partition_point(|f| *f < hz).min(self.0.len() - 1);
        let mut v = self.0.clone();
        let held = v[i];
        v[i..].fill(held);
        Self(v)
    }

    /// How uneven the curve is, in dB (RMS around its own average), where a match is
    /// judged. For a difference between two headphones: how different they sound.
    pub fn unevenness_db(&self) -> f64 {
        let m = mean(self.within(&JUDGED));
        mean(self.within(&JUDGED).map(|g| (g - m).powi(2))).sqrt()
    }

    /// Average over a frequency range.
    pub fn mean_over(&self, range: std::ops::RangeInclusive<f64>) -> f64 {
        mean(self.within(&range))
    }

    pub fn max(&self) -> f64 {
        self.0.iter().copied().fold(f64::NEG_INFINITY, f64::max)
    }

    fn within<'a>(
        &'a self,
        range: &'a std::ops::RangeInclusive<f64>,
    ) -> impl Iterator<Item = f64> + 'a {
        grid()
            .iter()
            .zip(&self.0)
            .filter(move |(f, _)| range.contains(f))
            .map(|(_, g)| *g)
    }
}

fn mean(values: impl Iterator<Item = f64>) -> f64 {
    let (sum, n) = values.fold((0.0, 0u32), |(s, n), v| (s + v, n + 1));
    if n == 0 { 0.0 } else { sum / f64::from(n) }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn points_are_interpolated_and_ends_held() {
        let pts: Vec<_> = (0..40)
            .map(|i| (30.0 * 2f64.powf(f64::from(i) / 4.0), f64::from(i)))
            .collect();
        let c = Curve::from_points(&pts).unwrap();
        assert_eq!(c.values()[0], 0.0);
        let i = grid().iter().position(|f| *f > 1000.0).unwrap();
        let want = (grid()[i] / 30.0).log2() * 4.0;
        assert!((c.values()[i] - want).abs() < 1e-6);
    }

    #[test]
    fn a_partial_or_broken_measurement_is_refused() {
        assert!(Curve::from_points(&[]).is_none());
        let narrow: Vec<_> = (0..50)
            .map(|i| (200.0 + f64::from(i) * 10.0, 0.0))
            .collect();
        assert!(Curve::from_points(&narrow).is_none());
        let nan: Vec<_> = (0..50)
            .map(|i| (20.0 + f64::from(i) * 400.0, f64::NAN))
            .collect();
        assert!(Curve::from_points(&nan).is_none());
    }

    #[test]
    fn level_alone_is_not_a_difference() {
        let c = Curve::from_fn(|_| 7.0);
        assert!(c.unevenness_db() < 1e-9);
        assert!(c.centred().max().abs() < 1e-9);
    }
}
