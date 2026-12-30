//! The tuning feature as the app uses it: what is connected, what is saved for it, and
//! what plays right now.

use std::sync::{Mutex, MutexGuard};

use music_core::FilterSegment;
use serde::{Deserialize, Serialize};

use crate::client::{Client, Error as ClientError};
use crate::curve::Curve;
use crate::db::{Database, Form, Model, best_pair};
use crate::hearing::{self, Beep, HearingCheck, Problem};
use crate::listen::{self, Answer, Focus, ListeningTest, Outcome, ROUNDS, Start, implied_error};
use crate::profiles::{Basis, Listener, Mode, OutputProfile, Profiles, Saved, Target, Taste};
use crate::refs::{self, Suggestion};
use crate::safety::{Listening, Safety, Warning};
use crate::tune::{Ears, Tuning, make_like};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Client(#[from] ClientError),
    #[error("not in the headphone database: {0}")]
    UnknownModel(String),
    /// An unmeasured device needs the listening test before it can imitate anything.
    #[error("take the listening test first")]
    NeedsTest,
    #[error("no listening test or hearing check is running")]
    NoTest,
    #[error("a hearing check needs headphones")]
    NeedsHeadphones,
    #[error("take the listening test on a measured headphone first")]
    NoTaste,
    #[error("no output is known yet")]
    NoOutput,
    /// Another choice was made while this one was still loading.
    #[error("replaced by a newer choice")]
    Superseded,
}

type Result<T> = std::result::Result<T, Error>;

/// Where sound comes out. `id` stays the same each time the same device connects.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Output {
    pub id: String,
    pub name: String,
    pub kind: String,
}

impl Output {
    fn could_be_headphones(&self) -> bool {
        matches!(self.kind.as_str(), "bluetooth" | "usb" | "headphones")
    }
}

/// What the service needs from the app.
pub trait Host: Send + Sync + 'static {
    /// Replaces the tuning filters in the player. Empty: the untouched sound.
    fn play_through(&self, filters: Vec<FilterSegment>);
    fn save(&self, profiles: &Profiles);
    fn save_listening(&self, listening: &Listening);
    /// Something in [`View`] changed.
    fn changed(&self);
}

/// Which version of a listening-test question is playing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    A,
    B,
}

/// How the last listening test ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TestResult {
    /// Its tuning is saved and playing.
    Applied,
    /// The original sound won, so nothing was changed.
    KeptOriginal,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TestView {
    /// From 0.
    pub round: usize,
    pub rounds: usize,
    pub focus: Focus,
    pub side: Side,
}

/// The hearing check in progress.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CheckView {
    /// Pitches done, of [`HearingCheck::STEPS`].
    pub step: usize,
    /// Which beep of this pitch, from 1; 0 while the volume is set.
    pub number: usize,
    /// Of the whole check, from 0 to 1.
    pub progress: f64,
    /// Still setting the volume. An answer of "heard" means that it is right.
    pub setting_volume: bool,
    /// It is set again because it changed during the check.
    pub volume_changed: bool,
    pub beep: Beep,
}

/// How the last hearing check ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckResult {
    /// Saved. `helps`: the ears differ enough for it to change the sound.
    Done {
        helps: bool,
        large_difference: bool,
    },
    Failed(Problem),
}

#[derive(Debug, Clone, PartialEq)]
pub struct SafetyView {
    pub on: bool,
    pub limit_db: f64,
    /// An estimate; `None` when nothing plays into the listener's ears.
    pub level_db: Option<f64>,
    pub week_share: f64,
    /// Shown until dismissed.
    pub warning: Option<Warning>,
}

/// Everything the UI shows.
#[derive(Debug, Clone, PartialEq)]
pub struct View {
    pub output: Option<Output>,
    pub profile: OutputProfile,
    pub listener: Listener,
    /// The original is playing, at matched loudness, for comparison.
    pub comparing: bool,
    pub test: Option<TestView>,
    pub last_test: Option<TestResult>,
    pub check: Option<CheckView>,
    pub last_check: Option<CheckResult>,
    pub safety: SafetyView,
}

/// A measured device and what it is compared with.
struct Pair {
    device: Curve,
    target: Curve,
    basis: Basis,
}

struct Test {
    questions: ListeningTest,
    side: Side,
    /// The tuning being improved on: the device already corrected.
    base: Tuning,
    /// For a measured device, what that correction was made from and the headphone
    /// the listener started from. Without it the test tunes device and taste together.
    measured: Option<(Pair, Option<String>)>,
}

#[derive(Default)]
struct State {
    output: Option<Output>,
    profiles: Profiles,
    comparing: bool,
    test: Option<Test>,
    last_test: Option<TestResult>,
    check: Option<HearingCheck>,
    volume_changed: bool,
    last_check: Option<CheckResult>,
    safety: Safety,
    warning: Option<Warning>,
    /// Listening time not yet saved.
    unsaved_secs: f64,
    /// Bumped by every choice, so a slow download can't replace a newer one.
    choice: u64,
}

impl State {
    fn output_id(&self) -> Result<String> {
        self.output
            .as_ref()
            .map(|o| o.id.clone())
            .ok_or(Error::NoOutput)
    }

    fn profile(&self) -> OutputProfile {
        self.output
            .as_ref()
            .map(|o| self.profiles.get(&o.id))
            .unwrap_or_default()
    }

    /// Whether the sound goes into someone's ears rather than a room.
    fn on_ears(&self) -> bool {
        self.output
            .as_ref()
            .is_some_and(Output::could_be_headphones)
            && !self.profile().speaker
    }

    fn ears(&self) -> Ears {
        let l = &self.profiles.listener;
        match &l.hearing {
            Some(h) if l.hearing_on && self.on_ears() => h.ears(),
            _ => Ears::default(),
        }
    }

    /// The tuning that plays now, with help for a weaker ear.
    fn active(&self) -> Tuning {
        let p = self.profile();
        match p.current() {
            // Switched off: the untouched sound.
            Some(_) if !p.enabled => Tuning::default(),
            Some(s) => s.tuning.with_ears(&self.ears()),
            None => Tuning::default().with_ears(&self.ears()),
        }
    }

    /// The filters now, and how loud they play compared with the untouched sound.
    fn playing(&self) -> (Vec<FilterSegment>, f64) {
        if let Some(t) = &self.test
            && let Some(q) = t.questions.question()
        {
            let ears = self.ears();
            let side = |g| t.base.plus(&listen::bands(g)).with_ears(&ears);
            let (a, b) = (side(&q.a), side(&q.b));
            let level = a.level_db().min(b.level_db());
            let (a, b) = a.matched_pair(&b);
            return match t.side {
                Side::A => (a, level),
                Side::B => (b, level),
            };
        }
        let t = self.active();
        let filters = if self.comparing {
            t.matched_original()
        } else {
            t.segments()
        };
        (filters, t.level_db())
    }

    fn filters(&self) -> Vec<FilterSegment> {
        self.playing().0
    }

    /// Whatever was in progress belonged to a sound that no longer plays.
    fn stop_all(&mut self) {
        self.comparing = false;
        self.test = None;
        self.check = None;
        self.choice += 1;
    }
}

pub struct Service<H> {
    client: Client,
    host: H,
    state: Mutex<State>,
}

impl<H: Host> Service<H> {
    pub fn new(client: Client, host: H, profiles: Profiles, listening: Listening) -> Self {
        Self {
            client,
            host,
            state: Mutex::new(State {
                profiles,
                safety: Safety::new(listening),
                ..State::default()
            }),
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Changes the state, then saves, plays and announces what follows from it. The
    /// lock is held throughout, so two changes reach the player in order.
    fn change<T>(&self, f: impl FnOnce(&mut State) -> Result<T>) -> Result<T> {
        let out = {
            let mut s = self.lock();
            let (profiles, filters) = (s.profiles.clone(), s.filters());
            let out = f(&mut s)?;
            // Neither makes sense on a speaker, however the output became one.
            if !s.on_ears() {
                s.check = None;
                s.safety.stopped();
            }
            if s.profiles != profiles {
                self.host.save(&s.profiles);
            }
            let now = s.filters();
            if now != filters {
                self.host.play_through(now);
            }
            out
        };
        self.host.changed();
        Ok(out)
    }

    pub fn view(&self) -> View {
        let s = self.lock();
        View {
            output: s.output.clone(),
            profile: s.profile(),
            listener: s.profiles.listener.clone(),
            comparing: s.comparing,
            test: s.test.as_ref().and_then(|t| {
                let q = t.questions.question()?;
                Some(TestView {
                    round: q.round,
                    rounds: ROUNDS,
                    focus: q.focus,
                    side: t.side,
                })
            }),
            last_test: s.last_test,
            check: s.check.as_ref().and_then(|c| {
                Some(CheckView {
                    step: c.step(),
                    number: c.number(),
                    progress: c.progress(),
                    setting_volume: c.setting_volume(),
                    volume_changed: c.setting_volume() && s.volume_changed,
                    beep: c.beep()?,
                })
            }),
            last_check: s.last_check,
            safety: SafetyView {
                on: s.safety.saved.on,
                limit_db: s.safety.saved.limit_db,
                level_db: s.safety.level_db,
                week_share: s.safety.week_share(),
                warning: s.warning,
            },
        }
    }

    /// The sound now comes out of `output`: play its own tuning. A comparison, listening
    /// test or hearing check was about the previous device, so it ends.
    pub fn set_output(&self, output: Output) {
        let _ = self.change(|s| {
            if s.output.as_ref().is_none_or(|o| o.id != output.id) {
                s.stop_all();
                s.last_test = None;
                s.last_check = None;
                s.safety.stopped();
            }
            s.output = Some(output);
            Ok(())
        });
    }

    /// Sends the current filters again, for a player that has just started.
    pub fn resend(&self) {
        let s = self.lock();
        self.host.play_through(s.filters());
    }

    fn update_profile(&self, f: impl FnOnce(&mut OutputProfile)) -> Result<()> {
        self.change(|s| {
            let id = s.output_id()?;
            s.comparing = false;
            s.last_test = None;
            s.choice += 1;
            s.profiles.update(&id, f);
            Ok(())
        })
    }

    pub fn set_enabled(&self, on: bool) -> Result<()> {
        self.update_profile(|p| p.enabled = on)
    }

    pub fn set_mode(&self, mode: Mode) -> Result<()> {
        self.update_profile(|p| p.mode = mode)
    }

    /// The output is a speaker: no hearing help or loudness warnings.
    pub fn set_speaker(&self, speaker: bool) -> Result<()> {
        self.update_profile(|p| p.speaker = speaker)
    }

    /// Forgets the tuning of the current output and mode.
    pub fn remove(&self) -> Result<()> {
        self.update_profile(|p| {
            p.saved.remove(&p.mode);
            if p.saved.is_empty() {
                p.enabled = false;
            }
        })
    }

    /// Plays the original at the tuned one's loudness, for a fair comparison.
    pub fn compare(&self, original: bool) -> Result<()> {
        self.change(|s| {
            s.comparing = original && s.active() != Tuning::default();
            Ok(())
        })
    }

    // ---- choosing headphones -------------------------------------------------------

    pub async fn search(&self, query: &str, limit: usize, online: bool) -> Result<Vec<Model>> {
        let db = self.client.database(online).await?;
        Ok(db.search(query, limit).into_iter().cloned().collect())
    }

    /// What the current output probably is, from its name. For the listener to confirm.
    pub async fn guess(&self, online: bool) -> Result<Vec<Model>> {
        let Some(output) = self.lock().output.clone() else {
            return Ok(Vec::new());
        };
        let db = self.client.database(online).await?;
        Ok(db.guess(&output.name).into_iter().cloned().collect())
    }

    /// Well-regarded headphones a measured device can get close to, best first.
    pub async fn suggest(&self, device: &str, online: bool) -> Result<Vec<Suggestion>> {
        let db = self.client.database(online).await?;
        let device = known(&db, device)?;
        let mine = self.client.curve(&device.measurements[0], online).await?;
        let mut curves = Vec::new();
        let mut failed = None;
        for r in refs::references(&db, device.form()) {
            if r.name == device.name {
                continue;
            }
            match self.client.curve(&r.measurements[0], online).await {
                Ok(c) => curves.push((r.name.clone(), c)),
                // One missing file shouldn't hide the others.
                Err(e) => failed = Some(e),
            }
        }
        match failed {
            Some(e) if curves.is_empty() => Err(e.into()),
            _ => Ok(refs::rank(&mine, &curves)),
        }
    }

    /// The same list for a device nobody measured. In no particular order: how close it
    /// can get isn't known.
    pub async fn references(&self, form: Form, online: bool) -> Result<Vec<String>> {
        let db = self.client.database(online).await?;
        Ok(refs::references(&db, form)
            .into_iter()
            .map(|m| m.name.clone())
            .collect())
    }

    /// Aims the current output at `target`. `device` is its model if it is in the
    /// database; without one the listening test stands in for a measurement, and
    /// neutral can't be told from the listener's own sound.
    pub async fn imitate(
        &self,
        device: Option<&str>,
        target: &Target,
        online: bool,
    ) -> Result<Saved> {
        let (output, mode, choice, liked, taste) = {
            let mut s = self.lock();
            s.choice += 1;
            let p = s.profile();
            let liked = p.current().and_then(|c| c.liked.clone());
            let taste = s.profiles.listener.taste.clone();
            (s.output_id()?, p.mode, s.choice, liked, taste)
        };
        let saved = match device {
            Some(d) => self.measured(d, target, taste, liked, online).await?,
            None => {
                let liked = liked.ok_or(Error::NeedsTest)?;
                self.estimated(liked, target, taste, online).await?
            }
        };
        self.change(|s| {
            if s.choice != choice {
                return Err(Error::Superseded);
            }
            s.stop_all();
            s.last_test = None;
            s.profiles.update(&output, |p| {
                p.enabled = true;
                p.saved.insert(mode, saved.clone());
            });
            Ok(saved)
        })
    }

    async fn measured(
        &self,
        device: &str,
        target: &Target,
        taste: Option<Taste>,
        liked: Option<Tuning>,
        online: bool,
    ) -> Result<Saved> {
        let (from, gains) = match target {
            Target::Neutral => (None, None),
            Target::Model(m) => (Some(m.clone()), None),
            Target::Mine => {
                let t = taste.ok_or(Error::NoTaste)?;
                (t.from, Some(t.gains))
            }
        };
        let pair = self.pair(device, from.as_deref(), online).await?;
        let goal = match gains {
            Some(g) => pair.target.zip(&listen::curve(&g), |a, b| a + b),
            None => pair.target,
        };
        let (tuning, quality) = make_like(&pair.device, &goal);
        Ok(Saved {
            basis: pair.basis,
            target: target.clone(),
            tuning,
            quality: Some(quality),
            liked,
        })
    }

    /// The curves of a measured device and what it should sound like (`None`: neutral).
    async fn pair(&self, device: &str, target: Option<&str>, online: bool) -> Result<Pair> {
        let db = self.client.database(online).await?;
        let device = known(&db, device)?;
        let (mine, theirs) = match target {
            Some(t) => {
                let (a, b) = best_pair(device, known(&db, t)?);
                (a, Some(b))
            }
            None => (&device.measurements[0], None),
        };
        let mut sources = vec![mine.source.clone()];
        let target = match theirs {
            Some(m) => {
                sources.push(m.source.clone());
                self.client.curve(m, online).await?
            }
            None => Curve::flat(),
        };
        sources.dedup();
        Ok(Pair {
            device: self.client.curve(mine, online).await?,
            target,
            basis: Basis::Measured {
                device: device.name.clone(),
                sources,
            },
        })
    }

    /// A model's own curve.
    async fn curve_of(&self, model: &str, online: bool) -> Result<Curve> {
        let db = self.client.database(online).await?;
        let m = &known(&db, model)?.measurements[0];
        Ok(self.client.curve(m, online).await?)
    }

    async fn estimated(
        &self,
        liked: Tuning,
        target: &Target,
        taste: Option<Taste>,
        online: bool,
    ) -> Result<Saved> {
        let (tuning, target) = match target {
            Target::Neutral | Target::Mine => (liked.clone(), Target::Mine),
            Target::Model(name) => {
                let theirs = self.curve_of(name, online).await?;
                let taste = match taste {
                    None => None,
                    Some(t) => {
                        let added = listen::curve(&t.gains);
                        Some(match &t.from {
                            None => added,
                            Some(f) => {
                                let from = self.curve_of(f, online).await?;
                                from.zip(&added, |a, b| a + b)
                            }
                        })
                    }
                };
                let device = implied_error(&liked, taste.as_ref());
                (make_like(&device, &theirs).0, target.clone())
            }
        };
        Ok(Saved {
            basis: Basis::Estimate,
            target,
            tuning,
            quality: None,
            liked: Some(liked),
        })
    }

    // ---- listening test --------------------------------------------------------------

    /// Starts a listening test on the current output. A measured device is corrected
    /// first, so the test finds the listener's taste; otherwise it tunes the device and
    /// their taste together.
    pub async fn start_test(&self, seed: u64, online: bool) -> Result<()> {
        let (choice, current, listener) = {
            let mut s = self.lock();
            s.output_id()?;
            s.choice += 1;
            let current = s.profile().current().cloned();
            (s.choice, current, s.profiles.listener.clone())
        };
        let mut test = Test {
            questions: ListeningTest::new(Start::unknown_device(), seed),
            side: Side::A,
            base: Tuning::default(),
            measured: None,
        };
        if let Some(Saved {
            basis: Basis::Measured { device, .. },
            target,
            ..
        }) = current
        {
            let from = match target {
                Target::Neutral => None,
                Target::Model(m) => Some(m),
                Target::Mine => listener.taste.as_ref().and_then(|t| t.from.clone()),
            };
            let pair = self.pair(&device, from.as_deref(), online).await?;
            let mut start = Start::taste();
            if let Some(h) = &listener.hearing
                && let Some(on) = &h.taken_on
                && listener.hearing_on
                // Only a better starting point: the test works without it.
                && let Ok(curve) = self.curve_of(on, online).await
            {
                let (voices, treble) = h.lean(&curve);
                start = start.leaning(voices, treble);
            }
            test.questions = ListeningTest::new(start, seed);
            test.base = make_like(&pair.device, &pair.target).0;
            test.measured = Some((pair, from));
        }
        self.change(|s| {
            if s.choice != choice {
                return Err(Error::Superseded);
            }
            s.stop_all();
            s.last_test = None;
            s.test = Some(test);
            Ok(())
        })
    }

    pub fn play_side(&self, side: Side) -> Result<()> {
        self.change(|s| {
            s.test.as_mut().ok_or(Error::NoTest)?.side = side;
            Ok(())
        })
    }

    pub fn answer(&self, answer: Answer) -> Result<()> {
        self.change(|s| {
            let id = s.output_id()?;
            let t = s.test.as_mut().ok_or(Error::NoTest)?;
            t.questions.answer(answer);
            t.side = Side::A;
            let Some(outcome) = t.questions.outcome() else {
                return Ok(());
            };
            let measured = s.test.take().and_then(|t| t.measured);
            let gains = match outcome {
                Outcome::Better(gains) => gains,
                Outcome::KeepOriginal => {
                    s.last_test = Some(TestResult::KeptOriginal);
                    return Ok(());
                }
            };
            let liked = listen::tuning(&gains);
            let saved = match measured {
                None => Saved {
                    basis: Basis::Estimate,
                    target: Target::Mine,
                    tuning: liked.clone(),
                    quality: None,
                    liked: Some(liked),
                },
                Some((pair, from)) => {
                    s.profiles.listener.taste = Some(Taste { from, gains });
                    let goal = pair.target.zip(&listen::curve(&gains), |a, b| a + b);
                    let (tuning, quality) = make_like(&pair.device, &goal);
                    Saved {
                        basis: pair.basis,
                        target: Target::Mine,
                        tuning,
                        quality: Some(quality),
                        liked: s.profile().current().and_then(|c| c.liked.clone()),
                    }
                }
            };
            s.profiles.update(&id, |p| {
                p.enabled = true;
                p.saved.insert(p.mode, saved);
            });
            s.last_test = Some(TestResult::Applied);
            Ok(())
        })
    }

    pub fn undo_answer(&self) -> Result<()> {
        self.change(|s| {
            let t = s.test.as_mut().ok_or(Error::NoTest)?;
            t.questions.undo();
            t.side = Side::A;
            Ok(())
        })
    }

    pub fn cancel_test(&self) -> Result<()> {
        self.change(|s| {
            s.test = None;
            Ok(())
        })
    }

    // ---- hearing check ---------------------------------------------------------------

    /// Starts a hearing check. The app pauses the music and plays each [`Beep`].
    pub fn start_check(&self, seed: u64) -> Result<()> {
        self.change(|s| {
            s.output_id()?;
            if !s.on_ears() {
                return Err(Error::NeedsHeadphones);
            }
            s.stop_all();
            s.last_check = None;
            s.check = Some(HearingCheck::new(seed));
            s.volume_changed = false;
            Ok(())
        })
    }

    /// The phone's volume changed during the check. What was found so far is worth
    /// nothing at another volume, so it starts over at setting it.
    pub fn check_volume_changed(&self, seed: u64) -> Result<()> {
        self.change(|s| {
            let c = s.check.as_mut().ok_or(Error::NoTest)?;
            if !c.setting_volume() {
                *c = HearingCheck::new(seed);
                s.volume_changed = true;
            }
            Ok(())
        })
    }

    pub fn answer_check(&self, heard: bool) -> Result<()> {
        self.change(|s| {
            let c = s.check.as_mut().ok_or(Error::NoTest)?;
            c.answer(heard);
            let Some(outcome) = c.outcome().cloned() else {
                return Ok(());
            };
            s.check = None;
            s.last_check = Some(match outcome {
                hearing::Outcome::Failed(why) => CheckResult::Failed(why),
                hearing::Outcome::Done(mut h) => {
                    if let Some(Basis::Measured { device, .. }) =
                        s.profile().current().map(|c| c.basis.clone())
                    {
                        h.taken_on = Some(device);
                    }
                    let result = CheckResult::Done {
                        helps: h.ears() != Ears::default(),
                        large_difference: h.large_difference(),
                    };
                    let l = &mut s.profiles.listener;
                    (l.hearing, l.hearing_on) = (Some(h), true);
                    result
                }
            });
            Ok(())
        })
    }

    pub fn cancel_check(&self) -> Result<()> {
        self.change(|s| {
            s.check = None;
            Ok(())
        })
    }

    /// Whether the weaker ear is helped.
    pub fn set_hearing_enabled(&self, on: bool) -> Result<()> {
        self.change(|s| {
            s.comparing = false;
            s.profiles.listener.hearing_on = on && s.profiles.listener.hearing.is_some();
            Ok(())
        })
    }

    /// Forgets the hearing check.
    pub fn remove_hearing(&self) -> Result<()> {
        self.change(|s| {
            s.comparing = false;
            s.last_check = None;
            s.profiles.listener.hearing = None;
            s.profiles.listener.hearing_on = false;
            Ok(())
        })
    }

    // ---- loudness --------------------------------------------------------------------

    /// Music played for the last `secs` seconds with the phone's volume `volume_db`
    /// below full. `now` is Unix time.
    pub fn played(&self, now: i64, secs: f64, volume_db: f64) {
        const SAVE_EVERY_SECS: f64 = 60.0;
        let mut s = self.lock();
        if !s.on_ears() || !volume_db.is_finite() {
            drop(s);
            return self.stopped();
        }
        let level = s.playing().1;
        let before = shown(&s.safety);
        let warning = s.safety.played(now, secs, volume_db + level);
        s.unsaved_secs += secs;
        if warning.is_some() {
            s.warning = warning;
        }
        if warning.is_some() || s.unsaved_secs >= SAVE_EVERY_SECS {
            s.unsaved_secs = 0.0;
            self.host.save_listening(&s.safety.saved);
        }
        let changed = warning.is_some() || shown(&s.safety) != before;
        drop(s);
        if changed {
            self.host.changed();
        }
    }

    pub fn stopped(&self) {
        let mut s = self.lock();
        let was = s.safety.level_db.is_some();
        s.safety.stopped();
        drop(s);
        if was {
            self.host.changed();
        }
    }

    /// Loudness warnings: on or off, and from which estimated level.
    pub fn set_warnings(&self, on: bool, limit_db: f64) {
        let mut s = self.lock();
        s.safety.saved.on = on;
        s.safety.set_limit(limit_db);
        s.warning = None;
        self.host.save_listening(&s.safety.saved);
        drop(s);
        self.host.changed();
    }

    pub fn dismiss_warning(&self) {
        self.lock().warning = None;
        self.host.changed();
    }
}

/// What the UI shows of the loudness, rounded, so it is only told when that changes.
fn shown(s: &Safety) -> (Option<i64>, i64) {
    (
        s.level_db.map(|l| l.round() as i64),
        (s.week_share() * 100.0).round() as i64,
    )
}

fn known<'a>(db: &'a Database, name: &str) -> Result<&'a Model> {
    db.get(name)
        .ok_or_else(|| Error::UnknownModel(name.to_owned()))
}
