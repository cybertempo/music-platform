//! The tuning feature as the app uses it: what is connected, what is saved for it, and
//! what plays right now.

use std::sync::{Mutex, MutexGuard};

use music_core::FilterSegment;
use serde::{Deserialize, Serialize};

use crate::client::{Client, Error as ClientError};
use crate::curve::Curve;
use crate::db::{Database, Form, Model, best_pair};
use crate::listen::{Answer, Focus, ListeningTest, Outcome, ROUNDS, implied_error};
use crate::profiles::{Basis, Mode, OutputProfile, Profiles, Saved};
use crate::refs::{self, Suggestion};
use crate::tune::{Tuning, make_like};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Client(#[from] ClientError),
    #[error("not in the headphone database: {0}")]
    UnknownModel(String),
    /// An unmeasured device needs the listening test before it can imitate anything.
    #[error("take the listening test first")]
    NeedsTest,
    #[error("no listening test is running")]
    NoTest,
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

/// What the service needs from the app.
pub trait Host: Send + Sync + 'static {
    /// Replaces the tuning filters in the player. Empty: the untouched sound.
    fn play_through(&self, filters: Vec<FilterSegment>);
    fn save(&self, profiles: &Profiles);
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

/// Everything the UI shows.
#[derive(Debug, Clone, PartialEq)]
pub struct View {
    pub output: Option<Output>,
    pub profile: OutputProfile,
    /// The original is playing, at matched loudness, for comparison.
    pub comparing: bool,
    pub test: Option<TestView>,
    pub last_test: Option<TestResult>,
}

struct Test {
    questions: ListeningTest,
    side: Side,
}

#[derive(Default)]
struct State {
    output: Option<Output>,
    profiles: Profiles,
    comparing: bool,
    test: Option<Test>,
    last_test: Option<TestResult>,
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

    fn filters(&self) -> Vec<FilterSegment> {
        if let Some(t) = &self.test
            && let Some(q) = t.questions.question()
        {
            let (a, b) = q.a.matched_pair(&q.b);
            return match t.side {
                Side::A => a,
                Side::B => b,
            };
        }
        match self.profile().active() {
            None => Vec::new(),
            Some(t) if self.comparing => t.matched_original(),
            Some(t) => t.segments(),
        }
    }
}

pub struct Service<H> {
    client: Client,
    host: H,
    state: Mutex<State>,
}

impl<H: Host> Service<H> {
    pub fn new(client: Client, host: H, profiles: Profiles) -> Self {
        Self {
            client,
            host,
            state: Mutex::new(State {
                profiles,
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
        }
    }

    /// The sound now comes out of `output`: play its own tuning. A comparison or
    /// listening test was about the previous device, so it ends.
    pub fn set_output(&self, output: Output) {
        let _ = self.change(|s| {
            if s.output.as_ref().is_none_or(|o| o.id != output.id) {
                s.comparing = false;
                s.test = None;
                s.last_test = None;
                s.choice += 1;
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
            s.comparing = original && s.profile().active().is_some();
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

    /// Makes the current output sound like `target` (`None`: neutral, or for an
    /// unmeasured device the plain listening-test result). `device` is its model if it
    /// is in the database; without one the listening test stands in for a measurement.
    pub async fn imitate(
        &self,
        device: Option<&str>,
        target: Option<&str>,
        online: bool,
    ) -> Result<Saved> {
        let (output, mode, choice, liked) = {
            let mut s = self.lock();
            s.choice += 1;
            let p = s.profile();
            let liked = p.current().and_then(|c| c.liked.clone());
            (s.output_id()?, p.mode, s.choice, liked)
        };
        let saved = match device {
            Some(d) => self.measured(d, target, liked, online).await?,
            None => {
                self.estimated(liked.ok_or(Error::NeedsTest)?, target, online)
                    .await?
            }
        };
        self.change(|s| {
            if s.choice != choice {
                return Err(Error::Superseded);
            }
            s.comparing = false;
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
        target: Option<&str>,
        liked: Option<Tuning>,
        online: bool,
    ) -> Result<Saved> {
        let db = self.client.database(online).await?;
        let device = known(&db, device)?;
        let (mine, theirs, mut sources) = match target {
            Some(t) => {
                let (a, b) = best_pair(device, known(&db, t)?);
                (
                    self.client.curve(a, online).await?,
                    self.client.curve(b, online).await?,
                    vec![a.source.clone(), b.source.clone()],
                )
            }
            None => {
                let a = &device.measurements[0];
                (
                    self.client.curve(a, online).await?,
                    Curve::flat(),
                    vec![a.source.clone()],
                )
            }
        };
        sources.dedup();
        let (tuning, quality) = make_like(&mine, &theirs);
        Ok(Saved {
            basis: Basis::Measured {
                device: device.name.clone(),
                sources,
            },
            target: target.map(str::to_owned),
            tuning,
            quality: Some(quality),
            liked,
        })
    }

    async fn estimated(&self, liked: Tuning, target: Option<&str>, online: bool) -> Result<Saved> {
        let tuning = match target {
            None => liked.clone(),
            Some(t) => {
                let db = self.client.database(online).await?;
                let theirs = self
                    .client
                    .curve(&known(&db, t)?.measurements[0], online)
                    .await?;
                make_like(&implied_error(&liked), &theirs).0
            }
        };
        Ok(Saved {
            basis: Basis::Estimate,
            target: target.map(str::to_owned),
            tuning,
            quality: None,
            liked: Some(liked),
        })
    }

    // ---- listening test --------------------------------------------------------------

    pub fn start_test(&self, seed: u64) -> Result<()> {
        self.change(|s| {
            s.output_id()?;
            s.comparing = false;
            s.last_test = None;
            s.choice += 1;
            s.test = Some(Test {
                questions: ListeningTest::new(seed),
                side: Side::A,
            });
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
            s.test = None;
            s.last_test = Some(match outcome {
                Outcome::KeepOriginal => TestResult::KeptOriginal,
                Outcome::Better(tuning) => {
                    s.profiles.update(&id, |p| {
                        p.enabled = true;
                        p.saved.insert(
                            p.mode,
                            Saved {
                                basis: Basis::Estimate,
                                target: None,
                                tuning: tuning.clone(),
                                quality: None,
                                liked: Some(tuning),
                            },
                        );
                    });
                    TestResult::Applied
                }
            });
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
}

fn known<'a>(db: &'a Database, name: &str) -> Result<&'a Model> {
    db.get(name)
        .ok_or_else(|| Error::UnknownModel(name.to_owned()))
}
