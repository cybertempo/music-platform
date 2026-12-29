//! Deciding what plays, in one step.
//!
//! Loading a song takes time, and so does fetching what follows the queue. The listener
//! may choose something else meanwhile. So a decision is made here with the queue and the
//! playback state both held: the queue moves and the new intent is claimed together, and
//! nothing can come in between. Whatever happens later carries the [`Token`] of its
//! decision. Once a newer decision was made that token is stale, and the late work
//! changes nothing.
//!
//! Commands to the player and events are sent while the state is held too, so they
//! arrive in the order of the decisions.
//!
//! Locks are taken in this order: queue, play state, anything else.

use music_core::{
    EngineEvent, Error, PlaybackState, PlayerCommand, PlaylistId, QueueEntryId, Result, Track,
};

use crate::media::HandleRole;
use crate::queue::{Advance, Queue, Trigger};
use crate::trouble::{Outcome, Pace};
use crate::{Engine, Heard, MAX_AUTO_SKIPS, PlayState, lock};

/// Proof of a decision, checked before acting on it later.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Token {
    pub(crate) generation: u64,
    /// [`Engine::which_queue`] at that time.
    queue: u64,
}

/// A song claimed for playing: it is current in the queue, and only has to be loaded.
#[must_use]
pub(crate) struct Turn {
    pub(crate) token: Token,
    pub(crate) entry: QueueEntryId,
    pub(crate) track: Track,
    pub(crate) start_ms: u64,
}

/// What has to be fetched before the queue can move on.
pub(crate) enum Refill {
    Radio,
    Fallback(PlaylistId),
}

/// What a plan makes of the queue.
pub(crate) enum Plan {
    /// Do what the queue said.
    Follow(Advance),
    /// The music stops here by itself, and Play starts the current entry again.
    Rest,
}

#[must_use]
pub(crate) enum Decision {
    /// If the song can't be played at all, go on with the one after it.
    Play(Turn),
    /// Play this one or fail.
    Load(Turn),
    Fetch(Refill, Token),
    Rest,
}

/// Something the listener chose, numbered in the order they asked. It may take a while to
/// look up. A choice they made earlier doesn't replace it once it has landed, and a Pause
/// after it holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub(crate) struct Request(u64);

/// Held while a song is looked up. Whoever waits for that may stop waiting, which ends the
/// work half-way; then nothing is loading any more, and Play starts it again.
#[must_use]
pub(crate) struct Unfinished<'a> {
    engine: &'a Engine,
    token: Token,
    /// The song before had ended, so Play starts it again from the beginning.
    ended: bool,
}

impl Drop for Unfinished<'_> {
    fn drop(&mut self) {
        let mut p = lock(&self.engine.inner.play);
        // Work that got to its end has cleared `loading`, or was replaced. A song the
        // player has already is none of its business, whatever happens to that since.
        if p.generation != self.token.generation || !p.loading || p.plays_on() {
            return;
        }
        if self.engine.unload(&mut p) {
            // A broken stream that was left for the next song.
            self.engine.send(PlayerCommand::Pause);
        }
        p.generation += 1;
        p.loading = false;
        p.wants_playing = false;
        if self.ended {
            p.position_ms = 0;
        }
        p.resume_at = Some(p.position_ms);
        p.state = PlaybackState::Paused;
        self.engine.emit(EngineEvent::PlaybackStateChanged {
            state: PlaybackState::Paused,
        });
    }
}

impl PlayState {
    /// The listener chose the song that plays now, with `r`.
    pub(crate) fn pick(&mut self, r: Request) {
        self.picked = self.picked.max(r);
        self.land(r);
    }

    /// Whether the player has a song that plays, or that is being loaded again to do so.
    /// Not a broken one the listener left while the next is fetched.
    fn plays_on(&self) -> bool {
        self.loaded && (!self.loading || self.recovery.is_some())
    }

    pub(crate) fn request(&mut self) -> Request {
        self.asked += 1;
        Request(self.asked)
    }

    /// What the listener chose with `r` plays now, unless they paused since.
    pub(crate) fn land(&mut self, r: Request) {
        self.landed = self.landed.max(r);
        self.wants_playing = self.paused_at < r;
    }
}

impl Engine {
    // ---- decisions -------------------------------------------------------------

    pub(crate) fn request(&self) -> Request {
        lock(&self.inner.play).request()
    }

    /// The listener chose a song or a collection that is looked up now.
    pub(crate) fn request_pick(&self) -> Request {
        let mut p = lock(&self.inner.play);
        let r = p.request();
        p.picked = r;
        r
    }

    /// Whether nothing the listener chose after `r` has taken its place. Checked with the
    /// queue held, before changing it.
    pub(crate) fn is_latest(&self, r: Request) -> bool {
        lock(&self.inner.play).landed <= r
    }

    /// Makes `entry` current and claims playback for it, as the listener asked with `r`.
    pub(crate) fn claim(&self, q: &mut Queue, entry: QueueEntryId, r: Request) -> Result<Turn> {
        let mut p = lock(&self.inner.play);
        let turn = self.claim_with(q, &mut p, entry, 0)?;
        p.pick(r);
        Ok(turn)
    }

    /// Makes `entry` current and claims playback for it. It plays if the listener still
    /// wants music, and otherwise waits paused.
    pub(crate) fn claim_with(
        &self,
        q: &mut Queue,
        p: &mut PlayState,
        entry: QueueEntryId,
        start_ms: u64,
    ) -> Result<Turn> {
        q.set_current(entry)?;
        let track = q
            .current()
            .map(|e| e.track.clone())
            .ok_or_else(|| Error::not_found("entry"))?;
        p.generation += 1;
        p.state = PlaybackState::Loading;
        p.position_ms = start_ms;
        p.resume_at = None;
        p.retries = 0;
        p.duration_ms = None;
        p.heard = Heard::default();
        p.loading = true;
        if self.unload(p) {
            // The old song must not keep playing under the new title while the new
            // one is looked up, nor carry on if that lookup fails.
            self.send(PlayerCommand::Pause);
        }
        let revision = q.revision();
        self.emit(EngineEvent::QueueUpdated { revision });
        self.emit(EngineEvent::TrackChanged {
            track: Some(track.id.clone()),
        });
        self.emit(EngineEvent::PlaybackStateChanged {
            state: PlaybackState::Loading,
        });
        Ok(Turn {
            token: self.token(p),
            entry,
            track,
            start_ms,
        })
    }

    pub(crate) fn token(&self, p: &PlayState) -> Token {
        Token {
            generation: p.generation,
            queue: self.which_queue(),
        }
    }

    /// Moves the queue on as `plan` says and claims what follows from it. `plan` returns
    /// `None` when there is nothing to do any more; it must not have changed anything then.
    pub(crate) fn decide(
        &self,
        plan: impl FnOnce(&mut Queue, &mut PlayState) -> Option<Plan>,
    ) -> Option<Decision> {
        let mut q = lock(&self.inner.queue);
        let mut p = lock(&self.inner.play);
        let step = match plan(&mut q, &mut p)? {
            Plan::Follow(step) => step,
            Plan::Rest => {
                self.rest(&q, &mut p);
                return Some(Decision::Rest);
            }
        };
        let (entry, start_ms, may_skip) = match step {
            Advance::Play(e) => (e, 0, true),
            Advance::RestorePrevious {
                entry: Some(e),
                position_ms,
            } => (e, position_ms, false),
            Advance::NeedRadio => return Some(self.fetch_first(&mut p, Refill::Radio)),
            Advance::NeedFallback(id) => {
                return Some(self.fetch_first(&mut p, Refill::Fallback(id)));
            }
            Advance::RestorePrevious { entry: None, .. } | Advance::Stop => {
                self.rest(&q, &mut p);
                return Some(Decision::Rest);
            }
        };
        match self.claim_with(&mut q, &mut p, entry, start_ms) {
            Ok(turn) if may_skip => Some(Decision::Play(turn)),
            Ok(turn) => Some(Decision::Load(turn)),
            Err(e) => {
                tracing::error!(error = %e, "the queue chose an entry it doesn't have");
                self.rest(&q, &mut p);
                Some(Decision::Rest)
            }
        }
    }

    /// Claims the next move for when `what` is there. A song still playing plays on.
    fn fetch_first(&self, p: &mut PlayState, what: Refill) -> Decision {
        p.generation += 1;
        // Also while a broken stream is being loaded again: that is over now.
        self.settle(p, Outcome::Superseded);
        p.loading |= !p.loaded;
        if p.loading {
            p.state = PlaybackState::Loading;
            self.emit(EngineEvent::PlaybackStateChanged {
                state: PlaybackState::Loading,
            });
        }
        Decision::Fetch(what, self.token(p))
    }

    /// The music stops by itself: the queue ran out. Everything stays queued.
    fn rest(&self, q: &Queue, p: &mut PlayState) {
        self.stop_player(p);
        p.position_ms = 0;
        p.resume_at = Some(0);
        let revision = q.revision();
        self.emit(EngineEvent::QueueUpdated { revision });
        self.emit(EngineEvent::PlaybackStateChanged {
            state: PlaybackState::Idle,
        });
    }

    /// Whatever the player still has is not what the listener wants any more. True if it had
    /// something.
    pub(crate) fn unload(&self, p: &mut PlayState) -> bool {
        let loaded = std::mem::take(&mut p.loaded);
        self.settle(p, Outcome::Superseded);
        p.pace = Pace::default();
        if loaded {
            let mut pre = lock(&self.inner.preload);
            pre.dropped = pre.entry;
        }
        loaded
    }

    pub(crate) fn stop_player(&self, p: &mut PlayState) {
        // A Stop drops the player's preload too.
        self.unload(p);
        self.forget_preload();
        p.generation += 1;
        p.load = 0;
        p.state = PlaybackState::Idle;
        p.loading = false;
        p.wants_playing = false;
        self.send(PlayerCommand::Stop);
        self.inner.media.release(HandleRole::Current);
        self.emit(EngineEvent::TrackChanged { track: None });
    }

    /// Notices when the work for `token` is dropped before it is done.
    pub(crate) fn unfinished(&self, token: Token, ended: bool) -> Unfinished<'_> {
        Unfinished {
            engine: self,
            token,
            ended,
        }
    }

    /// Whether `token` is still the latest decision.
    pub(crate) fn still(&self, token: Token) -> bool {
        lock(&self.inner.play).generation == token.generation
    }

    // ---- carrying them out -------------------------------------------------------

    /// Loads or fetches what was decided, and goes on from there.
    pub(crate) async fn carry_out(&self, mut decision: Decision) -> Result<()> {
        loop {
            let (what, token) = match decision {
                Decision::Play(turn) => return self.play(turn).await,
                Decision::Load(turn) => return self.load(turn).await,
                Decision::Rest => {
                    self.save_session();
                    return Ok(());
                }
                Decision::Fetch(what, token) => (what, token),
            };
            let _unfinished = self.unfinished(token, true);
            let name = match &what {
                Refill::Radio => "Radio",
                Refill::Fallback(_) => "The fallback playlist",
            };
            let fetched = match what {
                Refill::Radio => self.fetch_radio(1).await.map(|_| ()),
                Refill::Fallback(id) => self.fetch_fallback(&id).await.map(|_| ()),
            };
            let next = self.decide(|q, p| {
                if p.generation != token.generation {
                    return None;
                }
                if self.which_queue() != token.queue {
                    // A moment started or ended, so what was fetched isn't for this queue.
                    // A song that plays on in it isn't skipped; after one that is over,
                    // the new queue goes on.
                    return (!p.plays_on()).then(|| Plan::Follow(q.advance(Trigger::Skip)));
                }
                Some(match &fetched {
                    // Only a Play can come back now: the queue has entries after the
                    // current one again. Anything else means it ran out.
                    Ok(()) => match q.advance(Trigger::Skip) {
                        Advance::Play(e) => Plan::Follow(Advance::Play(e)),
                        _ => Plan::Rest,
                    },
                    Err(_) => Plan::Rest,
                })
            });
            let Some(next) = next else {
                return Ok(()); // The listener chose something else meanwhile.
            };
            if let Err(e) = fetched {
                tracing::warn!(error = %e, "{name} couldn't continue");
                self.emit(EngineEvent::Warning {
                    message: format!("{name} couldn't continue: {e}"),
                });
            }
            decision = next;
        }
    }

    /// Loads the song. One that can't be played at all (removed, region-locked, file gone)
    /// is skipped with a notice instead of stopping the queue, up to [`MAX_AUTO_SKIPS`] in
    /// a row.
    pub(crate) async fn play(&self, mut turn: Turn) -> Result<()> {
        for _ in 0..MAX_AUTO_SKIPS {
            let (token, entry) = (turn.token, turn.entry);
            let error = match self.load(turn).await {
                Err(e @ (Error::Unavailable { .. } | Error::NotFound { .. })) => e,
                other => return other,
            };
            let next = self.decide(|q, p| {
                if p.generation != token.generation || q.current().map(|e| e.id) != Some(entry) {
                    return None;
                }
                match q.advance(Trigger::Skip) {
                    Advance::Play(e) => Some(Plan::Follow(Advance::Play(e))),
                    _ => None,
                }
            });
            let Some(next) = next else {
                return Err(error);
            };
            self.emit(EngineEvent::Warning {
                message: format!("Skipped a song that can't be played: {error}"),
            });
            match next {
                Decision::Play(t) => turn = t,
                // Only a rest is left.
                _ => {
                    self.save_session();
                    return Ok(());
                }
            }
        }
        self.load(turn).await
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use music_core::{DeviceId, HostEnv, Os};

    #[test]
    fn a_song_the_player_has_is_not_paused_when_its_lookup_ends() {
        let dir = tempfile::tempdir().unwrap();
        let at = |n: &str| dir.path().join(n);
        std::fs::create_dir_all(at("data")).unwrap();
        let env = HostEnv {
            os: Os::Linux,
            device_id: DeviceId("test".into()),
            device_name: "test".into(),
            data_dir: at("data"),
            cache_dir: at("cache"),
            music_root: at("music"),
            library_dirs: vec![],
        };
        let (e, _cmds) = Engine::new(env, crate::Registry::new());
        let (token, done) = {
            let mut p = lock(&e.inner.play);
            p.loading = true;
            (e.token(&p), e.unfinished(e.token(&p), false))
        };
        {
            // It was handed over, broke at once and is being loaded again.
            let mut p = lock(&e.inner.play);
            p.loaded = true;
            p.wants_playing = true;
            e.begin(&mut p, true);
        }
        drop(done);
        let p = lock(&e.inner.play);
        assert!(p.loading && p.wants_playing && e.token(&p) == token);
    }
}
