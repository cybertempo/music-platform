//! Sleep timer: pauses the music after a time, at the end of the song, or after a number
//! of songs, optionally fading out first.
//!
//! It runs here, not in the screens, so it works with the phone locked. When it ends it
//! takes back the wish to play, the same way Pause does, so a lookup, retry, reconnect or
//! radio fetch that finishes later loads its song paused.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use music_core::{
    EngineEvent, Error, Feature, PlaybackState, PlayerCommand, PlayerEvent, QueueEntryId, Result,
};
use tokio::sync::{Notify, watch};

use crate::queue::{Advance, Trigger};
use crate::{Engine, lock, now_unix_ms, runtime};

/// Longest timer: a day.
pub const MAX_SLEEP: Duration = Duration::from_secs(24 * 3600);
/// Most songs a timer can wait for.
pub const MAX_SLEEP_SONGS: u32 = 999;
/// How long the fade lasts before a timer set in minutes ends.
const TIME_FADE: Duration = Duration::from_secs(30);
/// How long the fade lasts at the end of a song.
const SONG_FADE: Duration = Duration::from_secs(10);
/// Steps of a fade are this far apart: close enough together not to be heard.
const FADE_STEP: Duration = Duration::from_millis(100);
/// The volume comes back only once the pause has surely reached the speaker.
const RESTORE_DELAY: Duration = Duration::from_millis(500);
/// The clock is looked at again at least this often, because waiting doesn't count the
/// time the phone was asleep.
const LONGEST_WAIT: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SleepAfter {
    Time(Duration),
    EndOfSong,
    /// Songs played to their end, counting the one playing now. Skipped ones don't count.
    Songs(u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SleepTimer {
    pub after: SleepAfter,
    pub fade_out: bool,
}

/// What the screens show.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SleepView {
    /// `None` when no timer is on.
    pub timer: Option<SleepTimer>,
    /// When a timer set in minutes ends.
    pub ends_at_unix_ms: Option<u64>,
    /// Songs still to finish, for the other kinds.
    pub songs_left: Option<u32>,
    /// How many timers have run out since the app started.
    pub ended: u32,
}

struct Active {
    timer: SleepTimer,
    /// Two clocks: `Instant` stands still while the phone sleeps, and the wall clock can
    /// be set back. Whichever gets there first ends the timer.
    ends: Option<(Instant, u64)>,
    songs_left: u32,
}

impl Active {
    fn time_left(&self) -> Option<Duration> {
        let (at, unix) = self.ends?;
        let wall = Duration::from_millis(unix.saturating_sub(now_unix_ms()));
        Some(at.saturating_duration_since(Instant::now()).min(wall))
    }
}

/// The last the player said about the song it is playing.
#[derive(Default)]
struct Heard {
    entry: Option<QueueEntryId>,
    position: Option<(Duration, Instant)>,
    length: Option<Duration>,
    playing: bool,
}

impl Heard {
    fn time_left(&self) -> Option<Duration> {
        let (position, at) = self.position?;
        let since = if self.playing {
            at.elapsed()
        } else {
            Duration::ZERO
        };
        Some(self.length?.saturating_sub(position + since))
    }
}

struct State {
    active: Option<Active>,
    heard: Heard,
    /// Bumped by every change of timer; a watcher of an older one stops.
    turn: u64,
    ended: u32,
    /// 1.0 except during a fade.
    level: f32,
}

pub(crate) struct Runtime {
    state: Mutex<State>,
    /// Wakes the watcher when the player reports something.
    news: Notify,
    view: watch::Sender<SleepView>,
}

impl Default for Runtime {
    fn default() -> Self {
        Self {
            state: Mutex::new(State {
                active: None,
                heard: Heard::default(),
                turn: 0,
                ended: 0,
                level: 1.0,
            }),
            news: Notify::new(),
            view: watch::Sender::new(SleepView::default()),
        }
    }
}

impl Runtime {
    fn publish(&self, s: &State) {
        let a = s.active.as_ref();
        self.view.send_replace(SleepView {
            timer: a.map(|a| a.timer),
            ends_at_unix_ms: a.and_then(|a| a.ends).map(|(_, unix)| unix),
            songs_left: a.filter(|a| a.ends.is_none()).map(|a| a.songs_left),
            ended: s.ended,
        });
    }
}

/// What the watcher does next.
enum Step {
    Wait(Duration),
    Ended,
}

impl Engine {
    /// Turns the timer on, replaces it, or with `None` turns it off.
    pub fn set_sleep_timer(&self, timer: Option<SleepTimer>) -> Result<()> {
        if !self.has(Feature::SleepTimer) {
            return Err(Error::unsupported("the sleep timer"));
        }
        let valid = match timer.map(|t| t.after) {
            Some(SleepAfter::Time(d)) => !d.is_zero() && d <= MAX_SLEEP,
            Some(SleepAfter::Songs(n)) => (1..=MAX_SLEEP_SONGS).contains(&n),
            Some(SleepAfter::EndOfSong) | None => true,
        };
        if !valid {
            return Err(Error::invalid("sleep timer length"));
        }
        let sleep = &self.inner.sleep;
        let turn = {
            let mut s = lock(&sleep.state);
            s.turn += 1;
            s.active = timer.map(|timer| Active {
                timer,
                ends: match timer.after {
                    SleepAfter::Time(d) => {
                        Some((Instant::now() + d, now_unix_ms() + d.as_millis() as u64))
                    }
                    _ => None,
                },
                songs_left: match timer.after {
                    SleepAfter::Songs(n) => n,
                    _ => 1,
                },
            });
            self.set_level(&mut s, 1.0);
            sleep.publish(&s);
            s.turn
        };
        if timer.is_some() {
            let me = self.clone();
            runtime::spawn(async move { me.watch_sleep(turn).await });
        }
        // Whether the next song will be needed may have changed.
        self.sync_preload();
        Ok(())
    }

    /// The timer now and after every change.
    pub fn sleep_timer(&self) -> watch::Receiver<SleepView> {
        self.inner.sleep.view.subscribe()
    }

    async fn watch_sleep(&self, turn: u64) {
        loop {
            // Asked for before looking, so news in between isn't missed.
            let news = self.inner.sleep.news.notified();
            match self.sleep_step(turn) {
                None => return,
                Some(Step::Ended) => return self.fall_asleep(turn).await,
                Some(Step::Wait(d)) => {
                    let _ = tokio::time::timeout(d.min(LONGEST_WAIT), news).await;
                }
            }
        }
    }

    /// Sets the volume for this moment and says how long nothing changes. `None` when the
    /// timer was replaced or turned off.
    fn sleep_step(&self, turn: u64) -> Option<Step> {
        let current = lock(&self.inner.queue).current().map(|e| e.id);
        let mut s = lock(&self.inner.sleep.state);
        if s.turn != turn {
            return None;
        }
        let a = s.active.as_ref()?;
        let (left, fade) = match a.timer.after {
            SleepAfter::Time(total) => {
                let left = a.time_left()?;
                if left.is_zero() {
                    return Some(Step::Ended);
                }
                (Some(left), TIME_FADE.min(total / 2))
            }
            _ if a.songs_left == 1 && s.heard.entry == current => {
                let length = s.heard.length.unwrap_or_default();
                (s.heard.time_left(), SONG_FADE.min(length / 2))
            }
            _ => (None, SONG_FADE),
        };
        let fade = if a.timer.fade_out {
            fade
        } else {
            Duration::ZERO
        };
        // While paused the song's end comes no closer, so there is nothing to step through.
        let step = if a.ends.is_some() || s.heard.playing {
            FADE_STEP
        } else {
            LONGEST_WAIT
        };
        let (level, wait) = match left {
            Some(left) if left < fade => (left.as_secs_f32() / fade.as_secs_f32(), step),
            Some(left) => (1.0, left - fade),
            None => (1.0, LONGEST_WAIT),
        };
        self.set_level(&mut s, level);
        // Never spin: the end of a song is announced by the player.
        Some(Step::Wait(wait.max(Duration::from_millis(5))))
    }

    /// Sent while the state is locked, so an older level can't arrive last.
    fn set_level(&self, s: &mut State, level: f32) {
        if s.level != level {
            s.level = level;
            self.send(PlayerCommand::SetVolume { volume: level });
        }
    }

    async fn fall_asleep(&self, turn: u64) {
        {
            // Not while a song is being handed over: its Load would arrive after the
            // Pause and play.
            let _commit = self.inner.commit.lock().await;
            if !self.finish_sleep(turn) {
                return;
            }
            self.pause();
        }
        self.restore_level().await;
    }

    /// Ends timer `turn`; false if it isn't the one running any more.
    fn finish_sleep(&self, turn: u64) -> bool {
        let sleep = &self.inner.sleep;
        let mut s = lock(&sleep.state);
        if s.turn != turn || s.active.take().is_none() {
            return false;
        }
        s.turn += 1;
        s.ended += 1;
        sleep.publish(&s);
        tracing::info!("sleep timer ended");
        true
    }

    async fn restore_level(&self) {
        tokio::time::sleep(RESTORE_DELAY).await;
        let mut s = lock(&self.inner.sleep.state);
        self.set_level(&mut s, 1.0);
    }

    // ---- hooks in playback ---------------------------------------------------------

    /// The listener starts playback. A timer that ran out while the phone was asleep must
    /// not stop what they start now.
    pub(crate) fn wake_up(&self) {
        let overdue = {
            let s = lock(&self.inner.sleep.state);
            let left = s.active.as_ref().and_then(Active::time_left);
            left.is_some_and(|d| d.is_zero()).then_some(s.turn)
        };
        if let Some(turn) = overdue {
            self.finish_sleep(turn);
            let mut s = lock(&self.inner.sleep.state);
            self.set_level(&mut s, 1.0);
        }
    }

    /// Whether the music stops after the current song, so nothing needs preloading.
    pub(crate) fn sleeps_after_this_song(&self) -> bool {
        let s = lock(&self.inner.sleep.state);
        s.active
            .as_ref()
            .is_some_and(|a| a.ends.is_none() && a.songs_left == 1)
    }

    /// Everything the player reports, before the engine acts on it. Late reports about a
    /// song that isn't `current` any more are ignored.
    pub(crate) fn sleep_hears(&self, ev: &PlayerEvent, current: Option<QueueEntryId>) {
        let mut s = lock(&self.inner.sleep.state);
        let h = &mut s.heard;
        if let PlayerEvent::Position { entry, .. } | PlayerEvent::Duration { entry, .. } = ev {
            if Some(*entry) != current {
                return;
            }
            if h.entry != current {
                *h = Heard {
                    entry: current,
                    playing: h.playing,
                    ..Heard::default()
                };
            }
        }
        match ev {
            PlayerEvent::State { state, .. } => {
                // Freeze or restart the estimate at the moment this was heard.
                if let Some((position, at)) = &mut h.position {
                    if h.playing {
                        *position += at.elapsed();
                    }
                    *at = Instant::now();
                }
                h.playing = *state == PlaybackState::Playing;
            }
            PlayerEvent::Position { position_ms, .. } => {
                h.position = Some((Duration::from_millis(*position_ms), Instant::now()));
            }
            PlayerEvent::Duration { duration_ms, .. } => {
                h.length = Some(Duration::from_millis(*duration_ms));
            }
            _ => {}
        }
        if s.active.is_some() {
            self.inner.sleep.news.notify_one();
        }
    }

    /// A song played to its end. True when that was the last one before sleeping.
    fn count_song(&self) -> bool {
        let sleep = &self.inner.sleep;
        let turn = {
            let mut s = lock(&sleep.state);
            // A song played again starts from its beginning.
            s.heard.position = None;
            let Some(a) = s.active.as_mut().filter(|a| a.ends.is_none()) else {
                return false;
            };
            if a.songs_left > 1 {
                a.songs_left -= 1;
                sleep.publish(&s);
                return false;
            }
            s.turn
        };
        self.finish_sleep(turn)
    }

    /// The current song ended. If the timer waited for that, the queue moves on without
    /// playing, so Play carries on with the next song. True when it did.
    pub(crate) fn sleep_after_ended(&self) -> bool {
        if !self.count_song() {
            return false;
        }
        let step = lock(&self.inner.queue).advance(Trigger::Ended);
        self.stop_playback();
        let position_ms = match step {
            Advance::RestorePrevious { position_ms, .. } => position_ms,
            _ => 0,
        };
        {
            let mut p = lock(&self.inner.play);
            p.wants_playing = false;
            p.position_ms = position_ms;
            p.resume_at = Some(position_ms);
        }
        let revision = lock(&self.inner.queue).revision();
        self.emit(EngineEvent::QueueUpdated { revision });
        self.emit(EngineEvent::PlaybackStateChanged {
            state: PlaybackState::Idle,
        });
        self.save_session();
        self.restore_level_soon();
        true
    }

    /// The player went on to the preloaded song by itself.
    pub(crate) fn sleep_after_advance(&self) {
        // Nothing is preloaded before the last song's end, unless the timer was set in
        // that very moment. Then the new song stops where it starts.
        if self.count_song() {
            self.pause();
            self.restore_level_soon();
        }
    }

    fn restore_level_soon(&self) {
        let me = self.clone();
        runtime::spawn(async move { me.restore_level().await });
    }
}
