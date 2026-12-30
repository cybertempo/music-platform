//! The equalizer a listener sets by hand: ten bands, built-in tunings, tunings of their
//! own, and a choice of tuning per output.
//!
//! - **Off or flat is untouched sound:** [`Equalizer::segments`] is then empty.
//! - **Boosts don't distort:** with auto headroom on, everything is first turned down by
//!   what the curve can add at most (see [`peak`]).
//! - The filters are plain peaking ones, the only kind in the player's Android build
//!   (see `music_core::filter`).

use std::collections::BTreeMap;

use music_core::{AudioFilter, FilterContext, FilterSegment};
use music_tuning::peq::{Band, response};
use music_tuning::tune::loudness;
use serde::{Deserialize, Serialize};

mod peak;

pub const BANDS: usize = 10;
pub const BANDS_HZ: [f64; BANDS] = [
    31.0, 62.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16_000.0,
];
/// One octave wide, so neighbouring bands meet.
const Q: f64 = 1.41;
pub const MAX_GAIN_DB: f64 = 12.0;
pub const MIN_PREAMP_DB: f64 = -12.0;

/// Gain of each band in dB.
pub type Gains = [f64; BANDS];

pub const FLAT: &str = "Flat";
/// A curve set by hand that has no name yet. No saved tuning can be called this.
pub const CUSTOM: &str = "Custom";
/// What a tuning is called when it is kept without choosing a name.
const UNNAMED: &str = "My tuning";
pub const MAX_NAME_CHARS: usize = 40;

/// Starting points chosen by hand, not measured: taste differs, so each can be edited.
const PRESETS: [(&str, Gains); 16] = [
    (FLAT, [0.0; BANDS]),
    (
        "Bass boost",
        [5.0, 6.0, 5.0, 2.0, 0.0, -1.0, 0.0, 0.0, 1.0, 1.0],
    ),
    (
        "Vocals",
        [-3.0, -2.0, -2.0, -1.0, 1.0, 3.0, 4.0, 2.0, 0.0, -1.0],
    ),
    (
        "Acoustic",
        [1.0, 2.0, 1.0, -1.0, 0.0, 2.0, 2.0, 1.0, 3.0, 1.0],
    ),
    (
        "Warm",
        [2.0, 3.0, 3.0, 2.0, 1.0, 0.0, -1.0, -2.0, -3.0, -4.0],
    ),
    (
        "Workout",
        [4.0, 5.0, 3.0, 0.0, -2.0, 0.0, 2.0, 3.0, 3.0, 2.0],
    ),
    (
        "Late night",
        [-4.0, -3.0, 0.0, 1.0, 2.0, 2.0, 1.0, 0.0, -2.0, -4.0],
    ),
    // By genre.
    ("Pop", [1.0, 2.0, 1.0, 0.0, 0.0, 1.0, 2.0, 2.0, 2.0, 1.0]),
    ("Rock", [3.0, 4.0, 3.0, 0.0, -2.0, -1.0, 1.0, 3.0, 3.0, 2.0]),
    (
        "Hip-hop",
        [4.0, 5.0, 3.0, 1.0, -1.0, -1.0, 1.0, 1.0, 2.0, 2.0],
    ),
    ("R&B", [3.0, 4.0, 3.0, 1.0, -1.0, 0.0, 1.0, 1.0, 1.0, 1.0]),
    (
        "Electronic",
        [4.0, 4.0, 2.0, 0.0, -2.0, 0.0, 1.0, 2.0, 3.0, 3.0],
    ),
    (
        "Bollywood",
        [2.0, 3.0, 2.0, 0.0, 0.0, 2.0, 3.0, 2.0, 2.0, 1.0],
    ),
    (
        "Metal",
        [2.0, 3.0, 2.0, -1.0, -2.0, 0.0, 2.0, 3.0, 3.0, 1.0],
    ),
    ("Jazz", [1.0, 2.0, 1.0, 1.0, -1.0, -1.0, 0.0, 1.0, 2.0, 2.0]),
    (
        "Classical",
        [1.0, 1.0, 0.0, 0.0, 0.0, 0.0, -1.0, 1.0, 2.0, 2.0],
    ),
];

fn preset(name: &str) -> Option<Gains> {
    PRESETS.iter().find(|(n, _)| *n == name).map(|(_, g)| *g)
}

/// Names that differ only in capitals look the same in a list.
fn same_name(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum Error {
    #[error("no equalizer profile called {0:?}")]
    UnknownProfile(String),
    #[error("a tuning needs a name of 1 to {MAX_NAME_CHARS} characters")]
    BadName,
    #[error("there is already a tuning called {0:?}")]
    NameTaken(String),
    #[error("no such output")]
    UnknownOutput,
    #[error("there is no band {0}")]
    NoBand(usize),
    #[error("{0} dB is out of range")]
    OutOfRange(f64),
}

type Result<T> = std::result::Result<T, Error>;

/// A curve and the name it goes by.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Choice {
    profile: String,
    gains: Gains,
}

impl Default for Choice {
    fn default() -> Self {
        Self {
            profile: FLAT.into(),
            gains: [0.0; BANDS],
        }
    }
}

/// What is kept between runs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    enabled: bool,
    auto_headroom: bool,
    preamp_db: f64,
    /// For every output without its own.
    shared: Choice,
    /// Outputs given their own curve, by output id.
    outputs: BTreeMap<String, Choice>,
    /// The listener's own tunings, oldest first.
    own: Vec<Choice>,
    /// Read only: the single own curve kept before there could be several.
    #[serde(skip_serializing)]
    saved: Option<Gains>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            enabled: false,
            auto_headroom: true,
            preamp_db: 0.0,
            shared: Choice::default(),
            outputs: BTreeMap::new(),
            own: Vec::new(),
            saved: None,
        }
    }
}

impl Settings {
    /// Settings from disk, forced into range so they can never play dangerously loud, and
    /// with every tuning in use known by its name.
    fn checked(mut self) -> Self {
        self.preamp_db = self.preamp_db.clamp(MIN_PREAMP_DB, 0.0);
        if let Some(gains) = self.saved.take() {
            let name = self.free_name();
            for c in self.in_use() {
                if c.profile == CUSTOM && c.gains == gains {
                    c.profile.clone_from(&name);
                }
            }
            self.own.push(Choice {
                profile: name,
                gains,
            });
        }
        for c in &mut self.own {
            clamp(&mut c.gains);
        }
        let own = self.own.clone();
        for c in self.in_use() {
            clamp(&mut c.gains);
            if let Some(gains) = preset(&c.profile) {
                c.gains = gains;
            } else if !own.iter().any(|o| o.profile == c.profile) {
                c.profile = CUSTOM.into();
            }
        }
        self
    }

    /// The shared choice and every output's own.
    fn in_use(&mut self) -> impl Iterator<Item = &mut Choice> {
        self.outputs.values_mut().chain([&mut self.shared])
    }

    fn own(&self, name: &str) -> Option<Gains> {
        self.own.iter().find(|c| c.profile == name).map(|c| c.gains)
    }

    fn taken(&self, name: &str) -> bool {
        same_name(name, CUSTOM)
            || PRESETS.iter().any(|(n, _)| same_name(n, name))
            || self.own.iter().any(|c| same_name(&c.profile, name))
    }

    /// "My tuning", or "My tuning 2" and so on.
    fn free_name(&self) -> String {
        std::iter::once(UNNAMED.to_owned())
            .chain((2..).map(|n| format!("{UNNAMED} {n}")))
            .find(|n| !self.taken(n))
            .unwrap_or_default()
    }
}

fn clamp(gains: &mut Gains) {
    for g in gains {
        *g = g.clamp(-MAX_GAIN_DB, MAX_GAIN_DB);
    }
}

/// `name` as it is kept, if it can be one.
fn tidy(name: &str) -> Result<String> {
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    let long = name.chars().count() > MAX_NAME_CHARS;
    if name.is_empty() || long || name.chars().any(char::is_control) {
        return Err(Error::BadName);
    }
    Ok(name)
}

/// Everything the equalizer page shows.
#[derive(Debug, Clone, PartialEq)]
pub struct View {
    pub enabled: bool,
    pub profile: String,
    /// The built-in tunings.
    pub presets: Vec<String>,
    /// The listener's own tunings, oldest first.
    pub own: Vec<String>,
    pub gains: Gains,
    pub preamp_db: f64,
    pub auto_headroom: bool,
    pub bypass: bool,
    /// The current output's own profile; `None` when it uses the shared one.
    pub output_profile: Option<String>,
    /// How far everything is turned down when the equalizer plays: the preamp, or more
    /// if auto headroom needs it.
    pub applied_preamp_db: f64,
    /// Loud songs can distort: auto headroom is off and the preamp isn't low enough.
    pub may_distort: bool,
    /// The curve has changes [`Equalizer::save`] would keep.
    pub unsaved: bool,
    /// What the ten bands do together, as `(Hz, dB)` from 20 Hz to 20 kHz.
    pub response: Vec<(f64, f64)>,
}

/// What follows from the current gains; worked out once per change.
#[derive(Debug, Clone, Default)]
struct Derived {
    needed_db: f64,
    loudness_db: f64,
    response: Vec<(f64, f64)>,
}

#[derive(Debug, Clone, Default)]
pub struct Equalizer {
    settings: Settings,
    output: Option<String>,
    bypass: bool,
    held: bool,
    derived: Derived,
}

impl Equalizer {
    pub fn new(saved: Settings) -> Self {
        let mut eq = Self {
            settings: saved.checked(),
            ..Self::default()
        };
        eq.derive();
        eq
    }

    /// To keep between runs.
    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    fn choice(&self) -> &Choice {
        self.output
            .as_ref()
            .and_then(|o| self.settings.outputs.get(o))
            .unwrap_or(&self.settings.shared)
    }

    /// Changes the curve of the current output, or the shared one if it has none.
    fn choose(&mut self, profile: &str, gains: Gains) {
        let own = self
            .output
            .as_ref()
            .and_then(|o| self.settings.outputs.get_mut(o));
        *own.unwrap_or(&mut self.settings.shared) = Choice {
            profile: profile.into(),
            gains,
        };
        self.derive();
    }

    fn profile(&self, name: &str) -> Result<Gains> {
        let current = self.choice();
        preset(name)
            .or_else(|| self.settings.own(name))
            // Being edited, not saved yet.
            .or_else(|| (name == current.profile).then_some(current.gains))
            .ok_or_else(|| Error::UnknownProfile(name.into()))
    }

    // ---- what the listener does --------------------------------------------------------

    pub fn set_enabled(&mut self, on: bool) {
        self.settings.enabled = on;
        self.bypass = false;
    }

    /// Plays a tuning as it was saved, and turns the equalizer on to hear it.
    pub fn select(&mut self, name: &str) -> Result<()> {
        let gains = self.profile(name)?;
        self.choose(name, gains);
        self.set_enabled(true);
        Ok(())
    }

    /// Moves one band. A tuning of the listener's own keeps its name while it is edited;
    /// from anything else this starts a new curve, [`CUSTOM`].
    pub fn set_band(&mut self, index: usize, gain_db: f64) -> Result<()> {
        let now = self.choice();
        let (name, mut gains) = (now.profile.clone(), now.gains);
        let band = gains.get_mut(index).ok_or(Error::NoBand(index))?;
        if !(-MAX_GAIN_DB..=MAX_GAIN_DB).contains(&gain_db) {
            return Err(Error::OutOfRange(gain_db));
        }
        *band = gain_db;
        let own = self.settings.own(&name).is_some();
        self.choose(if own { &name } else { CUSTOM }, gains);
        self.set_enabled(true);
        Ok(())
    }

    /// Keeps the changes to the listener's own tuning that plays. Anything else becomes a
    /// new one with a name of ours.
    pub fn save(&mut self) {
        let mut name = self.choice().profile.clone();
        if self.settings.own(&name).is_none() {
            name = self.settings.free_name();
        }
        self.keep(name);
    }

    /// Keeps the current curve under `name`. `replace` allows overwriting another tuning
    /// of the listener's own; built-in ones can't be.
    pub fn save_as(&mut self, name: &str, replace: bool) -> Result<()> {
        let mut name = tidy(name)?;
        if self.settings.taken(&name) {
            let own = &self.settings.own;
            match own.iter().find(|c| same_name(&c.profile, &name)) {
                Some(c) if replace => name.clone_from(&c.profile),
                _ => return Err(Error::NameTaken(name)),
            }
        }
        self.keep(name);
        Ok(())
    }

    fn keep(&mut self, name: String) {
        let gains = self.choice().gains;
        let own = &mut self.settings.own;
        if let Some(c) = own.iter_mut().find(|c| c.profile == name) {
            let before = std::mem::replace(&mut c.gains, gains);
            // Other outputs playing this tuning follow, unless they have changes.
            for c in self.settings.in_use() {
                if c.profile == name && c.gains == before {
                    c.gains = gains;
                }
            }
        } else {
            own.push(Choice {
                profile: name.clone(),
                gains,
            });
        }
        self.choose(&name, gains);
    }

    pub fn rename(&mut self, name: &str, to: &str) -> Result<()> {
        let to = tidy(to)?;
        if self.settings.own(name).is_none() {
            return Err(Error::UnknownProfile(name.into()));
        }
        // Changing only its capitals is fine.
        if !same_name(name, &to) && self.settings.taken(&to) {
            return Err(Error::NameTaken(to));
        }
        self.relabel(name, &to);
        for c in &mut self.settings.own {
            if c.profile == name {
                c.profile.clone_from(&to);
            }
        }
        Ok(())
    }

    /// Forgets a tuning. Where it plays, the sound stays, as a curve without a name.
    pub fn delete(&mut self, name: &str) -> Result<()> {
        if self.settings.own(name).is_none() {
            return Err(Error::UnknownProfile(name.into()));
        }
        self.settings.own.retain(|c| c.profile != name);
        self.relabel(name, CUSTOM);
        Ok(())
    }

    fn relabel(&mut self, from: &str, to: &str) {
        for c in self.settings.in_use() {
            if c.profile == from {
                c.profile = to.into();
            }
        }
    }

    pub fn set_preamp(&mut self, db: f64) -> Result<()> {
        if !(MIN_PREAMP_DB..=0.0).contains(&db) {
            return Err(Error::OutOfRange(db));
        }
        self.settings.preamp_db = db;
        Ok(())
    }

    pub fn set_auto_headroom(&mut self, on: bool) {
        self.settings.auto_headroom = on;
    }

    /// Plays the original as loud as the equalized sound, for a fair comparison. Not kept
    /// between runs.
    pub fn set_bypass(&mut self, on: bool) {
        self.bypass = on && self.settings.enabled;
    }

    /// Gives an output its own curve, starting as `profile`. Later changes made while it
    /// plays stay with it. An empty `profile` makes it use the shared curve again.
    pub fn assign(&mut self, output: &str, profile: &str) -> Result<()> {
        if self.output.as_deref() != Some(output) && !self.settings.outputs.contains_key(output) {
            return Err(Error::UnknownOutput);
        }
        if profile.is_empty() {
            self.settings.outputs.remove(output);
        } else {
            // What plays now, with changes not saved yet, if that is what was named.
            let now = self.choice();
            let gains = if now.profile == profile {
                now.gains
            } else {
                self.profile(profile)?
            };
            let own = Choice {
                profile: profile.into(),
                gains,
            };
            self.settings.outputs.insert(output.into(), own);
        }
        self.derive();
        Ok(())
    }

    // ---- what the app reports ----------------------------------------------------------

    /// Sound now comes out of `output`: its own curve applies, if it has one.
    pub fn set_output(&mut self, output: &str) {
        if self.output.as_deref() != Some(output) {
            self.output = Some(output.into());
            self.bypass = false;
            self.derive();
        }
    }

    /// Steps aside while something else must be judged without it (the listening test).
    pub fn hold(&mut self, held: bool) {
        self.held = held;
    }

    // ---- what plays ----------------------------------------------------------------------

    fn derive(&mut self) {
        let bands = self.bands();
        let curve = response(&bands);
        let grid = music_tuning::curve::grid();
        self.derived = Derived {
            needed_db: peak::headroom_db(&bands),
            loudness_db: loudness(&curve),
            // A quarter of the grid is smooth enough to draw.
            response: grid
                .iter()
                .zip(curve.values())
                .step_by(4)
                .map(|(hz, db)| (*hz, *db))
                .collect(),
        };
    }

    /// The bands that do something.
    fn bands(&self) -> Vec<Band> {
        BANDS_HZ
            .iter()
            .zip(self.choice().gains)
            .filter(|(_, g)| *g != 0.0)
            .map(|(hz, gain_db)| Band {
                hz: *hz,
                q: Q,
                gain_db,
            })
            .collect()
    }

    fn applied_preamp_db(&self) -> f64 {
        let set = self.settings.preamp_db;
        if self.settings.auto_headroom {
            set.min(-self.derived.needed_db)
        } else {
            set
        }
    }

    /// The filters now. Empty: the untouched sound.
    pub fn segments(&self) -> Vec<FilterSegment> {
        let mut out = Vec::new();
        if !self.settings.enabled || self.held {
            return out;
        }
        let level = if self.bypass {
            self.level_db().min(0.0)
        } else {
            self.applied_preamp_db()
        };
        // Below what the filter's two decimals can say, there is nothing to change.
        if level <= -0.005 {
            out.push(FilterSegment::gain("eq_level", level));
        }
        let bands = self.bands();
        if !self.bypass && !bands.is_empty() {
            let each = bands
                .iter()
                .map(|b| format!("equalizer=f={}:t=q:w={}:g={}", b.hz, b.q, b.gain_db));
            out.push(FilterSegment {
                label: "eq_bands".into(),
                lavfi: each.collect::<Vec<_>>().join(","),
            });
        }
        out
    }

    /// How much louder music plays than untouched, in dB (negative: quieter).
    pub fn level_db(&self) -> f64 {
        if !self.settings.enabled || self.held {
            return 0.0;
        }
        self.applied_preamp_db() + self.derived.loudness_db
    }

    pub fn view(&self) -> View {
        let s = &self.settings;
        let now = self.choice();
        View {
            enabled: s.enabled,
            profile: now.profile.clone(),
            presets: PRESETS.iter().map(|(n, _)| (*n).into()).collect(),
            own: s.own.iter().map(|c| c.profile.clone()).collect(),
            gains: now.gains,
            preamp_db: s.preamp_db,
            auto_headroom: s.auto_headroom,
            bypass: self.bypass,
            output_profile: self
                .output
                .as_ref()
                .and_then(|o| s.outputs.get(o))
                .map(|c| c.profile.clone()),
            applied_preamp_db: self.applied_preamp_db(),
            may_distort: s.enabled && -self.applied_preamp_db() < self.derived.needed_db,
            unsaved: preset(&now.profile).is_none() && s.own(&now.profile) != Some(now.gains),
            response: self.derived.response.clone(),
        }
    }
}

/// The equalizer as a stage in the player's filter chain.
pub struct EqualizerFilter(pub Vec<FilterSegment>);

impl AudioFilter for EqualizerFilter {
    fn id(&self) -> &str {
        "equalizer"
    }
    fn order(&self) -> i32 {
        50
    }
    fn enabled(&self) -> bool {
        !self.0.is_empty()
    }
    fn segments(&self, _: &FilterContext) -> Vec<FilterSegment> {
        self.0.clone()
    }
}
