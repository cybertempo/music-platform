//! Playback problems: getting over them, telling the screens what is being done, and
//! reporting them to the diagnostics.
//!
//! The player gives up on a song when its stream stops coming: a tunnel, a lift, a
//! phone changing from Wi-Fi to mobile data. Pressing play again usually works, so the
//! engine does that by itself, and goes on from where the music stopped. How long it
//! waits, and whether trying again makes sense at all, depends on the [`Cause`].

use std::time::Duration;

use music_core::{
    EngineEvent, Error, Feature, PlaybackState, PlayerCommand, PlayerErrorKind, QueueEntryId,
    Result, SourceId, TrackId,
};
use music_diagnostics::{Category, Facts, Outcome as Ending, Report};
use tokio::sync::watch;
use tokio::time::Instant;

use crate::cause::{Cause, Failure};
use crate::media::{HandleRole, Kept};
use crate::steps::Token;
use crate::{About, Engine, PlayState, lock, now_unix_ms};

/// The waits before each try when the network is to blame. The first is only long enough
/// for the rest of the player's messages about the same failure to arrive; the later ones
/// outlast a short loss of signal. No cause gets more tries than this.
pub const RECOVERY_DELAYS: [Duration; 4] = [
    Duration::from_millis(250),
    Duration::from_secs(2),
    Duration::from_secs(5),
    Duration::from_secs(10),
];

/// How long a song waits for the device to get a network again. Music that starts long
/// after it stopped would startle more than help.
pub const OFFLINE_WAIT: Duration = Duration::from_secs(5 * 60);

/// A network that just appeared needs a moment before it works.
const NETWORK_SETTLES: Duration = Duration::from_millis(500);

/// After this much more music the trouble is over, and the next one gets all its tries.
const RECOVERED_AFTER_MS: u64 = 10_000;

/// A stream that ends with more than this left to play was cut off.
const CUT_OFF_MS: u64 = 10_000;

/// The player reports its place about once a second, so when a song ends its last place is
/// less than this from the end. While a broken stream is being loaded again, an end further
/// away isn't the song's: loading it again loses nothing.
const END_MS: u64 = 2_000;

/// Playback that got less far than this since the last try didn't get anywhere.
const SAME_PLACE_MS: u64 = 2_000;

/// The player reports its place about once a second. One that did within this time was
/// still playing.
const PLAYING_WITHIN: Duration = Duration::from_millis(1_500);

/// How often to look at a player that reported an error but plays on, and after how many
/// more reports of its place (about a second each) the error didn't matter. A stream that
/// ends later than that is noticed as cut off.
const PLAYED_ON_STEPS: u8 = 10;
const WATCH: Duration = Duration::from_millis(2_500);

/// Two reports further apart than this are a jump, not playing.
const LONGEST_STEP_MS: u64 = 5_000;

/// What the screens say about a song that broke. There is none while music plays.
#[derive(Debug, Clone, PartialEq)]
pub struct Trouble {
    pub state: TroubleState,
    /// The try under way or waited for, out of how many.
    pub attempt: u32,
    pub attempts: u32,
    /// When that is (unix ms). Once it failed: when the provider wants to be asked again,
    /// if it said so.
    pub next_at: Option<u64>,
    /// The cause's name, as in its report: `network`, `refused`, …
    pub code: &'static str,
    pub error: Error,
    pub source: SourceId,
    /// Its report in the diagnostics, once it failed.
    pub incident: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TroubleState {
    Reconnecting,
    WaitingForConnection,
    /// The provider said to come back later.
    WaitingForProvider,
    Failed,
}

/// What is being done about the current trouble. There is one at a time, and it is over
/// once it isn't the one in [`crate::PlayState`] any more: the music came back, or the
/// listener paused, skipped, stopped or chose something. Everything that waits checks
/// that before it changes anything.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Recovery {
    id: u64,
    /// The song is being loaded again. Otherwise it still plays, and is only watched.
    reloading: bool,
}

/// Why a [`Recovery`] is over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Outcome {
    /// The error didn't stop the music.
    PlayedOn,
    /// The music went on before the next try.
    CameBack,
    /// The song was handed to the player again.
    Loaded,
    /// What was left in the buffer ran out, so it needs loading after all.
    CutOff,
    /// Whoever was at it stopped before it was done.
    Dropped,
    /// The listener paused.
    Paused,
    /// The listener skipped, stopped, pressed Play or chose something.
    Superseded,
    GaveUp,
}

impl Outcome {
    fn as_str(self) -> &'static str {
        match self {
            Self::PlayedOn => "the music played on",
            Self::CameBack => "the music came back by itself",
            Self::Loaded => "handed to the player again",
            Self::CutOff => "the buffer ran out",
            Self::Dropped => "try dropped",
            Self::Paused => "try cancelled: paused",
            Self::Superseded => "try cancelled: something else was chosen",
            Self::GaveUp => "no tries left",
        }
    }
}

/// One stretch of trouble with one song, from the first error until the music has played
/// on for a while, the engine gave up or the listener stepped in. It becomes one report,
/// however many tries it took.
#[derive(Debug)]
pub(crate) struct Episode {
    since: u64,
    began: Instant,
    track: TrackId,
    /// Where the music stopped.
    position_ms: u64,
    /// The latest failure.
    failure: Failure,
    /// Tries made.
    tries: usize,
    /// Where the music was when the last of them began.
    from_ms: u64,
    /// The kept file was thrown away once already.
    refetched: bool,
    /// The music moved again: when, and where.
    back: Option<(Instant, u64)>,
}

/// How the music moves, going by the player's reports.
#[derive(Debug, Default)]
pub(crate) struct Pace {
    last_ms: Option<u64>,
    moved_at: Option<Instant>,
    /// Steps forward since the last trouble or jump.
    steps: u8,
    /// The listener went elsewhere while the song is loaded again. What the player still
    /// says is about the place they left.
    left: bool,
}

impl Pace {
    /// For a jump in a song that is being loaded again.
    pub(crate) fn left() -> Self {
        Self {
            left: true,
            ..Self::default()
        }
    }

    fn sample(&mut self, position_ms: u64) {
        let step = self.last_ms.map(|l| position_ms.saturating_sub(l));
        self.last_ms = Some(position_ms);
        if step.is_some_and(|s| (1..=LONGEST_STEP_MS).contains(&s)) {
            self.steps = self.steps.saturating_add(1);
            self.moved_at = Some(Instant::now());
        } else {
            self.steps = 0;
        }
    }

    fn playing(&self) -> bool {
        self.moved_at
            .is_some_and(|at| at.elapsed() < PLAYING_WITHIN)
    }
}

/// On whose behalf a song is loaded. The load is dropped once that is out of date.
#[derive(Clone, Copy)]
pub(crate) enum Claim {
    /// It was chosen, to start here.
    Turn { token: Token, start_ms: u64 },
    /// It broke, and goes on from wherever the listener has it now.
    Recovery(Recovery),
}

impl Claim {
    pub(crate) fn holds(self, p: &PlayState) -> bool {
        match self {
            Self::Turn { token, .. } => p.generation == token.generation,
            Self::Recovery(r) => p.recovery == Some(r),
        }
    }

    pub(crate) fn start_ms(self, p: &PlayState) -> u64 {
        match self {
            Self::Turn { start_ms, .. } => start_ms,
            Self::Recovery(_) => p.position_ms,
        }
    }
}

/// Watches over the work on a [`Recovery`]. If that work is dropped before it is done, the
/// recovery is over, so the song doesn't wait for a try that never comes.
struct AtWork<'a> {
    engine: &'a Engine,
    recovery: Recovery,
}

impl Drop for AtWork<'_> {
    fn drop(&mut self) {
        let mut p = lock(&self.engine.inner.play);
        if p.recovery != Some(self.recovery) {
            return;
        }
        self.engine.settle(&mut p, Outcome::Dropped);
        // Otherwise the song still plays.
        if self.recovery.reloading {
            p.wants_playing = false;
            if self.engine.park(&mut p) {
                self.engine.send(PlayerCommand::Pause);
            }
        }
    }
}

/// What a try waits for.
enum Wait {
    For(Duration),
    Network,
}

pub(crate) struct Attempt {
    recovery: Recovery,
    track: TrackId,
    wait: Wait,
    /// Kept bytes to throw away first.
    refetch: Option<Kept>,
}

impl Engine {
    /// The player reports that `entry` can't go on. Tries again from the same place, and
    /// ends in `Error` when that keeps failing.
    pub(crate) async fn recover(
        &self,
        about: About,
        entry: QueueEntryId,
        kind: PlayerErrorKind,
        message: String,
    ) -> Result<()> {
        let first = {
            let q = lock(&self.inner.queue);
            let mut p = lock(&self.inner.play);
            let Some(e) = q
                .current()
                .filter(|e| e.id == entry && p.loaded && about.holds(&p))
            else {
                return Ok(());
            };
            let track = e.track.id.clone();
            if p.recovery.is_some() {
                // One failure makes the player log several errors ("connection refused",
                // then "failed to open"). They are all about the trouble in hand.
                self.note(&track, &format!("also: {message}"));
                return Ok(());
            }
            let f = self.why(&track, kind, &message);
            let at = clock(p.position_ms);
            self.note(&track, &format!("the player stopped at {at}: {}", f.detail));
            if f.cause != Cause::Unreadable && !p.wants_playing {
                // Nobody waits for it. Play loads it again.
                self.park(&mut p);
                return Ok(());
            }
            if f.cause != Cause::Unreadable && p.pace.playing() {
                self.failed_again(&mut p, &track, &f);
                Err(self.begin(&mut p, false))
            } else {
                match self.next_attempt(&mut p, &track, &f) {
                    Some(attempt) => Ok(attempt),
                    None => {
                        self.fail(&mut p, &track, f);
                        return Ok(());
                    }
                }
            }
        };
        let watched = match first {
            Ok(attempt) => {
                // A failure was announced already, so the player's report was handled.
                let _ = self.reload(entry, attempt).await;
                return Ok(());
            }
            Err(watched) => watched,
        };
        // Not every error stops the music, and what is in the buffer plays on after one.
        // Loading again now would only interrupt it.
        let work = AtWork {
            engine: self,
            recovery: watched,
        };
        let attempt = loop {
            tokio::time::sleep(WATCH).await;
            let q = lock(&self.inner.queue);
            let mut p = lock(&self.inner.play);
            if p.recovery != Some(watched) {
                return Ok(());
            }
            if p.pace.playing() {
                if p.pace.steps >= PLAYED_ON_STEPS {
                    self.settle(&mut p, Outcome::PlayedOn);
                    return Ok(());
                }
                continue;
            }
            let Some(track) = q.current().map(|e| e.track.id.clone()) else {
                return Ok(());
            };
            let f = self.why(&track, kind, &message);
            match self.next_attempt(&mut p, &track, &f) {
                Some(attempt) => break attempt,
                None => {
                    self.fail(&mut p, &track, f);
                    return Ok(());
                }
            }
        };
        drop(work);
        let _ = self.reload(entry, attempt).await;
        Ok(())
    }

    /// The next song couldn't be looked up. When it followed by itself, the listener isn't
    /// looking at the screen, so it is worth the same patience as a song that broke.
    pub(crate) fn follow_up(&self, claim: Claim, track: &TrackId, e: &Error) -> Option<Attempt> {
        let mut p = lock(&self.inner.play);
        if !claim.holds(&p) || !p.by_itself || !p.wants_playing {
            return None;
        }
        let f = if self.streams(track) && self.connection().is_offline() {
            Failure::offline()
        } else {
            Failure::lookup(e)
        };
        matches!(f.cause, Cause::NoInternet | Cause::Network)
            .then(|| self.next_attempt(&mut p, track, &f))?
    }

    /// The stream ended long before the song does, see [`Self::cut_off`].
    pub(crate) async fn recover_cut_off(&self, about: About, entry: QueueEntryId) -> Result<()> {
        {
            // Whatever was being watched has stopped now.
            let mut p = lock(&self.inner.play);
            if !about.holds(&p) {
                return Ok(());
            }
            self.settle(&mut p, Outcome::CutOff);
            p.pace = Pace::default();
        }
        self.recover(
            about,
            entry,
            PlayerErrorKind::Network,
            "stream cut off".into(),
        )
        .await
    }

    /// Loads the broken song again when its time has come, as often as `next_attempt`
    /// allows. An error was announced already.
    pub(crate) async fn reload(&self, entry: QueueEntryId, mut attempt: Attempt) -> Result<()> {
        let mut work = AtWork {
            engine: self,
            recovery: attempt.recovery,
        };
        loop {
            if !self.its_time(&mut attempt).await? {
                return Ok(());
            }
            self.inner.registry.links().forget(&attempt.track);
            if let Some(kept) = attempt.refetch.take() {
                match self.inner.media.throw_away(kept).await {
                    Ok(()) => self.step("cache", "threw the kept copy away"),
                    Err(e) => self.step("cache", &format!("couldn't drop the kept copy: {e}")),
                }
            }
            let prepared = self.prepare(&attempt.track).await;
            if let Err(e) = &prepared {
                let mut p = lock(&self.inner.play);
                if p.recovery != Some(attempt.recovery) {
                    return Ok(());
                }
                self.note(
                    &attempt.track,
                    &format!("looking the song up again failed: {e}"),
                );
                let f = if self.streams(&attempt.track) && self.connection().is_offline() {
                    Failure::offline()
                } else {
                    Failure::lookup(e)
                };
                if let Some(next) = self.next_attempt(&mut p, &attempt.track, &f) {
                    attempt = next;
                    work.recovery = attempt.recovery;
                    continue;
                }
            }
            return self
                .commit_load(
                    Claim::Recovery(attempt.recovery),
                    entry,
                    &attempt.track,
                    prepared,
                )
                .await;
        }
    }

    /// Waits until the try may start. False when it isn't wanted any more; an error when
    /// the network stayed away.
    async fn its_time(&self, attempt: &mut Attempt) -> Result<bool> {
        let mut net = self.inner.connection.subscribe();
        if let Wait::For(wait) = attempt.wait {
            let before = net.borrow_and_update().clone();
            // Another network may do at once what this one didn't.
            let another = async {
                net.wait_for(|c| c.online == Some(true) && *c != before)
                    .await
                    .map(drop)
            };
            tokio::select! {
                () = tokio::time::sleep(wait) => {}
                Ok(()) = another => {
                    self.step("playback", "the network changed; trying now");
                    tokio::time::sleep(NETWORK_SETTLES).await;
                }
            }
            if !self.needs_network(&attempt.track) || !self.connection().is_offline() {
                return Ok(self.in_hand(attempt.recovery));
            }
            // It would fail for certain, so it isn't spent.
            let mut p = lock(&self.inner.play);
            if p.recovery != Some(attempt.recovery) {
                return Ok(false);
            }
            if let Some(ep) = &mut p.episode {
                ep.tries = ep.tries.saturating_sub(1);
                ep.failure = Failure::offline();
            }
            self.show_waiting(&p, None);
        }
        self.step("playback", "waiting for a network");
        let back = async { net.wait_for(|c| !c.is_offline()).await.is_ok() };
        let back = tokio::time::timeout(OFFLINE_WAIT, back).await == Ok(true);
        if back {
            tokio::time::sleep(NETWORK_SETTLES).await;
        }
        let mut p = lock(&self.inner.play);
        if p.recovery != Some(attempt.recovery) {
            return Ok(false);
        }
        if !back {
            self.fail(&mut p, &attempt.track, Failure::offline());
            return Err(Error::Offline);
        }
        Ok(true)
    }

    fn in_hand(&self, r: Recovery) -> bool {
        lock(&self.inner.play).recovery == Some(r)
    }

    /// Ends what is being done about the trouble. This is the only place that does.
    pub(crate) fn settle(&self, p: &mut PlayState, outcome: Outcome) -> Option<Recovery> {
        let over = p.recovery.take();
        if over.is_some() {
            self.step("playback", outcome.as_str());
        }
        let tried = p.episode.as_ref().is_some_and(|ep| ep.tries > 0);
        match outcome {
            Outcome::PlayedOn if !tried => p.episode = None,
            Outcome::Paused => self.stepped_in(p, "paused"),
            Outcome::Superseded => self.stepped_in(p, "something else was chosen"),
            // Not over before the music has played on for a while.
            _ => {}
        }
        over
    }

    /// The listener did something about the trouble themselves, or had no need to.
    fn stepped_in(&self, p: &mut PlayState, how: &str) {
        self.show(None);
        match &p.episode {
            Some(ep) if ep.back.is_some() => self.close(p, Ending::Recovered, None),
            Some(_) => self.close(p, Ending::Cancelled, Some(how)),
            None => None,
        };
    }

    // ---- reporting -------------------------------------------------------------

    /// Counts another failure of `track` towards the trouble it is in.
    fn failed_again(&self, p: &mut PlayState, track: &TrackId, f: &Failure) {
        let (position_ms, now) = (p.position_ms, Instant::now());
        let ep = p.episode.get_or_insert_with(|| Episode {
            since: now_unix_ms(),
            began: now,
            track: track.clone(),
            position_ms,
            failure: f.clone(),
            tries: 0,
            from_ms: position_ms,
            refetched: false,
            back: None,
        });
        ep.failure = f.clone();
    }

    /// Ends the trouble and reports it.
    fn close(&self, p: &mut PlayState, how: Ending, by: Option<&str>) -> Option<u64> {
        let ep = p.episode.take()?;
        let (over, at) = ep.back.unwrap_or((Instant::now(), p.position_ms));
        let category = match how {
            Ending::Recovered => Category::Recovered,
            Ending::Failed | Ending::Cancelled => Category::Playback,
        };
        let detail = self.unnamed(&ep.track, &ep.failure.detail);
        let facts = Facts {
            source: Some(ep.track.source().to_string()),
            connection: Some(self.connection().kind).filter(|k| !k.is_empty()),
            position_ms: Some(ep.position_ms),
            duration_ms: p.duration_ms,
            outcome: Some(how),
            ended_by: by.map(Into::into),
            attempts: Some(ep.tries as u32),
            elapsed_ms: Some((over - ep.began).as_millis() as u64),
            http_status: ep.failure.http_status,
            position_kept: match how {
                Ending::Recovered => Some(at.abs_diff(ep.position_ms) < LONGEST_STEP_MS),
                Ending::Failed => Some(p.resume_at == Some(ep.position_ms)),
                Ending::Cancelled => None,
            },
        };
        self.inner.registry.diagnostics().report(
            Report::new(category, "playback", ep.failure.cause.code(), &detail)
                .facts(facts)
                .since(ep.since),
        )
    }

    /// The song can't be played, so playback ends in `Error`. Playing it again goes on
    /// from the same place.
    pub(crate) fn fail(&self, p: &mut PlayState, track: &TrackId, f: Failure) {
        self.note(track, &format!("gave up: {}", f.error));
        self.inner.registry.links().forget(track);
        p.resume_at = Some(p.position_ms);
        self.failed_again(p, track, &f);
        let attempt = p.episode.as_ref().map_or(0, |ep| ep.tries as u32);
        let incident = self.close(p, Ending::Failed, None);
        self.settle(p, Outcome::GaveUp);
        if self.unload(p) {
            self.send(music_core::PlayerCommand::Pause);
        }
        p.state = PlaybackState::Error;
        self.show(Some(Trouble {
            state: TroubleState::Failed,
            attempt,
            attempts: attempt,
            next_at: match f.cause {
                Cause::RateLimited { after: Some(a) } => Some(now_unix_ms() + a.as_millis() as u64),
                _ => None,
            },
            code: f.cause.code(),
            error: f.error.clone(),
            source: track.source().clone(),
            incident,
        }));
        self.emit(EngineEvent::PlaybackStateChanged {
            state: PlaybackState::Error,
        });
        self.emit(EngineEvent::PlaybackFailed {
            track: track.clone(),
            error: f.error,
        });
    }

    /// What the screens should say about the song that broke, now and after every change.
    pub fn trouble(&self) -> watch::Receiver<Option<Trouble>> {
        self.inner.trouble.subscribe()
    }

    fn show(&self, t: Option<Trouble>) {
        self.inner.trouble.send_if_modified(|now| {
            let differs = *now != t;
            *now = t;
            differs
        });
    }

    /// Says what is waited for: the try after `wait`, or a network.
    fn show_waiting(&self, p: &PlayState, wait: Option<Duration>) {
        let Some(ep) = &p.episode else { return };
        let cause = ep.failure.cause;
        self.show(Some(Trouble {
            state: match (wait, cause) {
                (None, _) => TroubleState::WaitingForConnection,
                (_, Cause::RateLimited { .. }) => TroubleState::WaitingForProvider,
                _ => TroubleState::Reconnecting,
            },
            attempt: ep.tries as u32,
            attempts: cause.tries().max(ep.tries) as u32,
            next_at: wait.map(|w| now_unix_ms() + w.as_millis() as u64),
            code: cause.code(),
            error: ep.failure.error.clone(),
            source: ep.track.source().clone(),
            incident: None,
        }));
    }

    /// Takes the trouble in hand, in place of anything done about it before.
    pub(crate) fn begin(&self, p: &mut PlayState, reloading: bool) -> Recovery {
        p.recoveries += 1;
        p.pace.steps = 0;
        p.ended_meanwhile = false;
        let r = Recovery {
            id: p.recoveries,
            reloading,
        };
        p.recovery = Some(r);
        r
    }

    /// The broken song stays where it is until the listener presses Play, which loads it
    /// again from there. Returns whether the player had it.
    fn park(&self, p: &mut PlayState) -> bool {
        let loaded = self.unload(p);
        p.loading = false;
        p.resume_at = Some(p.position_ms);
        p.state = PlaybackState::Paused;
        self.emit(EngineEvent::PlaybackStateChanged {
            state: PlaybackState::Paused,
        });
        loaded
    }

    /// The listener paused: nothing is tried behind their back.
    pub(crate) fn pause_recovery(&self, p: &mut PlayState) {
        if self.settle(p, Outcome::Paused).is_some_and(|r| r.reloading) {
            self.park(p);
        }
    }

    /// A new player took over: the app's window was made anew while the engine lived on. It
    /// has nothing the last one was given, so the song waits, paused at its place, until
    /// Play loads it again.
    pub fn player_replaced(&self) {
        let mut p = lock(&self.inner.play);
        if p.loaded {
            self.settle(&mut p, Outcome::Superseded);
            self.park(&mut p);
            p.wants_playing = false;
        }
        // Late reports of the last player are about nothing any more.
        p.load = 0;
        self.forget_preload();
        if let Some(af) = p.filters.clone() {
            self.send(PlayerCommand::SetFilters { af });
        }
    }

    /// A place the player reports. When the song that is being loaded again turns out to
    /// play, it is left alone. True if the player said before that it has ended, which only
    /// counts now.
    pub(crate) fn sample_pace(&self, p: &mut PlayState, position_ms: u64) -> bool {
        p.pace.sample(position_ms);
        self.came_back(p)
    }

    /// The song that is being loaded again ended. That is the broken stream giving up, or
    /// what was in the buffer played to the song's end; reports of its place that are still
    /// on their way can tell. True if it is known already.
    pub(crate) fn ends_meanwhile(&self, p: &mut PlayState) -> bool {
        if !p.loaded || !p.recovery.is_some_and(|r| r.reloading) {
            return false;
        }
        p.ended_meanwhile = true;
        self.came_back(p)
    }

    fn came_back(&self, p: &mut PlayState) -> bool {
        // Unless it is loaded, the reports are about the song before.
        if !p.loaded || p.pace.left || !p.recovery.is_some_and(|r| r.reloading) {
            return false;
        }
        // Not back: some players report 0 once they have ended.
        let last = p.pace.last_ms.unwrap_or(0).max(p.position_ms);
        if p.ended_meanwhile {
            // With no length to go by, the music has to have moved on after the trouble.
            let ends_there = match p.duration_ms {
                Some(d) => last.saturating_add(END_MS) >= d,
                None => p.pace.steps > 0,
            };
            if !ends_there {
                // The buffer ran out. The new stream goes on from there.
                p.position_ms = last;
                return false;
            }
        } else if p.pace.steps < 2 {
            // One step may be a report from just before the trouble.
            return false;
        }
        self.settle(p, Outcome::CameBack);
        p.loading = false;
        p.position_ms = last;
        p.state = PlaybackState::Playing;
        self.emit(EngineEvent::PlaybackStateChanged {
            state: PlaybackState::Playing,
        });
        let ended = std::mem::take(&mut p.ended_meanwhile);
        if ended {
            // The player never got this try, so an end here is the first one at this place.
            if let Some(ep) = &mut p.episode {
                ep.tries = ep.tries.saturating_sub(1);
                ep.back = Some((Instant::now(), last));
            }
        }
        ended
    }

    /// The music is at `position_ms`, and nothing is being loaded. Once it has played on
    /// for a while, the trouble is over.
    pub(crate) fn music_moves(&self, p: &mut PlayState, position_ms: u64) {
        let moved = p.pace.steps > 0;
        let Some(ep) = p.episode.as_mut().filter(|_| p.recovery.is_none()) else {
            return;
        };
        let over = position_ms >= ep.from_ms + RECOVERED_AFTER_MS;
        if !moved && !over {
            return;
        }
        if ep.back.is_none() {
            ep.back = Some((Instant::now(), position_ms));
            self.show(None);
        }
        if over {
            self.close(p, Ending::Recovered, None);
        }
    }

    /// Whether the player's "ended" really is a stream cut off long before its end. The
    /// player can't tell the two apart, and going on would skip the rest of the song.
    pub(crate) fn cut_off(&self, about: About, entry: QueueEntryId) -> bool {
        let q = lock(&self.inner.queue);
        let p = lock(&self.inner.play);
        if !about.holds(&p) || !p.loaded || p.loading || q.current().map(|e| e.id) != Some(entry) {
            return false;
        }
        let short = p
            .duration_ms
            .is_some_and(|d| p.position_ms.saturating_add(CUT_OFF_MS) < d);
        // Ending twice at the same place, with nothing wrong with the stream, means the
        // file is shorter than it says.
        let again = got_nowhere(&p);
        short && (!again || self.inner.media.recent_problem().is_some())
    }

    /// The next try after `f`, if there is one left and it can help. What the player says
    /// from here on is about the broken stream.
    fn next_attempt(&self, p: &mut PlayState, track: &TrackId, f: &Failure) -> Option<Attempt> {
        let before = p.episode.as_ref().map(|ep| ep.failure.cause);
        let nowhere = got_nowhere(p);
        self.failed_again(p, track, f);
        if !self.has(Feature::AutoRecovery) {
            return None;
        }
        let ep = p.episode.as_mut()?;
        // Nothing was wrong with the network, so what was kept from it must be bad. Bytes
        // that change on disk are found by their checksums; this is for ones that arrived
        // that way.
        let suspect = f.cause == Cause::Unreadable || (f.cause == Cause::Unknown && nowhere);
        let refetch = (suspect && !ep.refetched)
            .then(|| self.inner.media.served(HandleRole::Current))
            .flatten()
            // Without a network a copy can't be replaced.
            .filter(|k| !matches!(k, Kept::Copy(_)) || !self.connection().is_offline());
        let wait = if !self.streams(track) {
            // A file on this device doesn't get better by waiting.
            let once = ep.tries == 0 && !matches!(f.cause, Cause::Unreadable | Cause::Gone);
            Wait::For(once.then_some(RECOVERY_DELAYS[0])?)
        } else if f.cause == Cause::NoInternet {
            Wait::Network
        } else if refetch.is_some() {
            ep.refetched = true;
            Wait::For(RECOVERY_DELAYS[0])
        } else {
            // The first failure has nothing before it.
            let before = before.filter(|_| ep.tries > 0);
            Wait::For(f.cause.wait(ep.tries, before)?)
        };
        ep.from_ms = p.position_ms;
        ep.back = None;
        let wait_for = match wait {
            Wait::For(w) => {
                ep.tries += 1;
                let line = format!("try {} in {:.1} s", ep.tries, w.as_secs_f32());
                self.step("playback", &line);
                Some(w)
            }
            Wait::Network => None,
        };
        self.show_waiting(p, wait_for);
        p.loading = true;
        p.heard.interrupted();
        // One that never played is still being loaded.
        if p.loaded && p.state != PlaybackState::Buffering {
            p.state = PlaybackState::Buffering;
            self.emit(EngineEvent::PlaybackStateChanged {
                state: PlaybackState::Buffering,
            });
        }
        Some(Attempt {
            recovery: self.begin(p, true),
            track: track.clone(),
            wait,
            refetch,
        })
    }

    /// Whether playing `track` as it is loaded now needs a network.
    fn needs_network(&self, track: &TrackId) -> bool {
        self.streams(track) && !self.inner.media.plays_copy_of(track)
    }

    /// Whether `track` comes from the network, though the cache may hold it.
    fn streams(&self, track: &TrackId) -> bool {
        track.source().as_str() != "local" && self.saved_file(track).is_none()
    }

    fn why(&self, track: &TrackId, kind: PlayerErrorKind, message: &str) -> Failure {
        if !self.needs_network(track) {
            return Failure::player(kind, message, None);
        }
        if kind != PlayerErrorKind::Decode && self.connection().is_offline() {
            return Failure {
                detail: format!("{message} (no network)"),
                ..Failure::offline()
            };
        }
        Failure::player(kind, message, self.inner.media.recent_problem().as_deref())
    }

    // ---- noting ----------------------------------------------------------------

    /// Notes what the engine did, as context for a problem.
    pub(crate) fn step(&self, component: &str, text: &str) {
        self.inner.registry.diagnostics().step(component, text);
    }

    /// Notes something about `track`, without saying which song it is.
    pub(crate) fn note(&self, track: &TrackId, line: &str) {
        self.step("playback", &self.unnamed(track, line));
    }

    fn unnamed(&self, track: &TrackId, line: &str) -> String {
        // Replacing a very short id would garble the text; real ones are longer.
        if track.local().len() >= 6 {
            line.replace(track.local(), "<song>")
        } else {
            line.to_owned()
        }
    }
}

/// The last try didn't bring the music any further.
fn got_nowhere(p: &PlayState) -> bool {
    let ep = p.episode.as_ref().filter(|ep| ep.tries > 0);
    ep.is_some_and(|ep| p.position_ms < ep.from_ms + SAME_PLACE_MS)
}

/// `83456` → `1:23`
pub(crate) fn clock(ms: u64) -> String {
    format!("{}:{:02}", ms / 60_000, ms / 1000 % 60)
}
