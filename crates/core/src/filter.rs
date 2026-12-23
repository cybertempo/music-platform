//! Audio filters compiled to libmpv `af` syntax.
//!
//! Each filter owns one or more labelled segments. [`compose_af`] joins them into a
//! single `lavfi` graph, set with `PlayerCommand::SetFilters`.
//!
//! **One graph, not one per segment.** mpv 0.35.1 with FFmpeg 6.0 (the pair in
//! media_kit's Android build) can't pass audio from one `lavfi` filter to the next: it
//! refuses every frame ("Layout indicates a different number of channels") and the
//! song is silent. mpv 0.35.1 sends an `af-command` to every filter in a graph, so
//! changing one filter means setting the whole chain again.
//!
//! **Only `equalizer` exists on Android.** media_kit's Android libmpv is built with
//! two FFmpeg filters, `equalizer` and `overlay`: no `volume`, no shelves, and no
//! `aresample`, so FFmpeg can't convert formats between filters either. A segment
//! using anything else works on desktop and breaks playback on the phone.
//! [`FilterSegment::gain`] covers plain level changes, and [`compose_af`] has mpv
//! convert the audio before the first filter.

use serde::{Deserialize, Serialize};

use crate::Track;
use crate::error::{Error, Result};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FilterSegment {
    /// `[a-z0-9_]+`, unique across the chain.
    pub label: String,
    /// The body inside `lavfi=[...]`, e.g. `equalizer=f=1000:t=o:w=1:g=3.0`.
    pub lavfi: String,
}

impl FilterSegment {
    /// A plain level change: a peaking filter so wide that it is flat from 20 Hz to
    /// 20 kHz.
    pub fn gain(label: impl Into<String>, db: f64) -> Self {
        Self {
            label: label.into(),
            lavfi: format!("equalizer=f=1000:t=q:w=0.0001:g={db:.2}"),
        }
    }
}

/// Converts to 64-bit float, one of the planar formats `equalizer` needs, using mpv's
/// own converter. 64-bit also keeps the filters' rounding far below audibility.
const TO_FLOAT: &str = "format=format=doublep";

/// Per-track inputs some filters need (loudness normalisation).
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct FilterContext {
    pub loudness_db: Option<f32>,
}

impl FilterContext {
    pub fn for_track(track: &Track, stream_loudness_db: Option<f32>) -> Self {
        Self {
            loudness_db: stream_loudness_db.or(track.loudness_db),
        }
    }
}

/// A filter in the playback chain: the EQ, loudness normalisation, ...
/// Filters are pure: they turn their own state into segments and never talk to
/// the player directly.
pub trait AudioFilter: Send + Sync + 'static {
    fn id(&self) -> &str;
    /// Lower runs first. Loudness (gain) should run before EQ so the EQ's
    /// auto-preamp is computed on normalised audio.
    fn order(&self) -> i32;
    fn enabled(&self) -> bool;
    fn segments(&self, ctx: &FilterContext) -> Vec<FilterSegment>;
}

/// Joins enabled filters into one `af` property value, validating labels. Empty when
/// there is nothing to do, which leaves the audio untouched.
pub fn compose_af(filters: &[&dyn AudioFilter], ctx: &FilterContext) -> Result<String> {
    let mut sorted: Vec<_> = filters.iter().filter(|f| f.enabled()).collect();
    sorted.sort_by_key(|f| f.order());
    let mut seen = std::collections::HashSet::new();
    let mut parts = Vec::new();
    for f in sorted {
        for seg in f.segments(ctx) {
            let valid = !seg.label.is_empty()
                && seg
                    .label
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
            if !valid {
                return Err(Error::invalid(format!(
                    "bad filter label {:?} from {}",
                    seg.label,
                    f.id()
                )));
            }
            if !seen.insert(seg.label.clone()) {
                return Err(Error::invalid(format!(
                    "duplicate filter label {:?}",
                    seg.label
                )));
            }
            if seg.lavfi.contains([']', '[']) {
                return Err(Error::invalid(format!(
                    "brackets in lavfi of {:?}",
                    seg.label
                )));
            }
            parts.push(seg.lavfi);
        }
    }
    if parts.is_empty() {
        return Ok(String::new());
    }
    Ok(format!("{TO_FLOAT},@fx:lavfi=[{}]", parts.join(",")))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct F(&'static str, i32, bool, Vec<(&'static str, &'static str)>);
    impl AudioFilter for F {
        fn id(&self) -> &str {
            self.0
        }
        fn order(&self) -> i32 {
            self.1
        }
        fn enabled(&self) -> bool {
            self.2
        }
        fn segments(&self, _: &FilterContext) -> Vec<FilterSegment> {
            self.3
                .iter()
                .map(|(l, v)| FilterSegment {
                    label: (*l).into(),
                    lavfi: (*v).into(),
                })
                .collect()
        }
    }

    #[test]
    fn composes_in_order_and_skips_disabled() {
        let eq = F(
            "eq",
            10,
            true,
            vec![("eq0", "equalizer=f=31:t=o:w=1:g=2.0")],
        );
        let loud = F("loudness", 0, true, vec![("loud", "equalizer=f=1000:g=-3")]);
        let off = F("off", 5, false, vec![("x", "anull")]);
        let af = compose_af(&[&eq, &loud, &off], &FilterContext::default()).unwrap();
        assert_eq!(
            af,
            "format=format=doublep,@fx:lavfi=[equalizer=f=1000:g=-3,equalizer=f=31:t=o:w=1:g=2.0]"
        );
    }

    #[test]
    fn no_filters_leaves_the_audio_untouched() {
        assert_eq!(compose_af(&[], &FilterContext::default()).unwrap(), "");
    }

    #[test]
    fn rejects_duplicate_and_bad_labels() {
        let a = F("a", 0, true, vec![("same", "anull")]);
        let b = F("b", 1, true, vec![("same", "anull")]);
        assert!(compose_af(&[&a, &b], &FilterContext::default()).is_err());
        let bad = F("c", 0, true, vec![("Bad-Label", "anull")]);
        assert!(compose_af(&[&bad], &FilterContext::default()).is_err());
    }
}
