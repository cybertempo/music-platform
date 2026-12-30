//! Moment mode: while it is on, the app plays for what the listener wants right now
//! instead of their general taste. They either type a few words or pick the first songs.
//!
//! It works like memory next to a disk. The mode reads the general taste, but nothing
//! heard in it is written to the listening history, and turning it off forgets it and
//! brings back what was queued before. Only what is needed to carry on after Android
//! closes the app is stored, until the mode ends.
//!
//! `music-recommend` understands the words and ranks the songs; this file fetches them
//! and keeps the queue going.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};

use music_core::{
    EngineEvent, Error, Feature, QueueEntryId, Result, SearchItem, SearchKind, SearchQuery, Shelf,
    Track, TrackId,
};
use music_recommend::moment::Search;
use music_recommend::{Candidate, Moment, Signals, closest, mix};
use serde::{Deserialize, Serialize};

use crate::commands::{SEARCH_TIMEOUT, personal};
use crate::queue::{EndBehaviour, EntryOrigin, Queue, Reason};
use crate::steps::Request;
use crate::taste::{DAY_MS, in_parallel};
use crate::{Engine, lock, now_unix_ms, runtime};

const MOMENT_KEY: &str = "moment";
const BEFORE_KEY: &str = "moment.before";
/// The [`Reason`] code of a song a moment picked.
pub const MOMENT_REASON: &str = "moment";
const ALGORITHM_VERSION: u32 = 1;

/// Songs queued at a time for a description.
pub const MOMENT_LEN: usize = 40;
/// Songs queued at a time after the listener's picks. Few, so a song they add soon
/// changes what follows.
pub const SIMILAR_LEN: usize = 10;
/// The latest picks that decide what is similar.
pub const MAX_PICKS: usize = 5;
/// A moment left on ends after this long without music, so last night's party doesn't
/// decide this morning's songs.
pub const MOMENT_IDLE_MS: u64 = 4 * 3_600_000;
/// Searches made among other listeners' playlists: the fullest ones, which come first.
const LISTENER_SEARCHES: usize = 4;
/// Longer than this is a whole album or "jukebox" in one video, not a song.
const LONGEST_SONG_MS: u64 = 15 * 60_000;
const PLAYLISTS_PER_SEARCH: usize = 4;

/// In memory only, and emptied whenever a moment starts or ends.
#[derive(Default)]
struct Fetched {
    lists: Option<Vec<List>>,
    similar: HashMap<TrackId, Vec<Track>>,
}

#[derive(Default)]
pub(crate) struct Runtime {
    /// Held while the stored state is read, changed and written back.
    state: Mutex<()>,
    /// Bumped by every start and stop, so a slow start that was overtaken is dropped.
    turn: AtomicU64,
    /// Bumped, with the queue held, whenever another queue takes its place.
    swaps: AtomicU64,
    fetched: Mutex<Fetched>,
}

/// What a moment goes by.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MomentKind {
    Words(Moment),
    /// The listener's picks, oldest first. Empty until they play the first one.
    Songs(Vec<Track>),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Active {
    kind: MomentKind,
    /// When it started or a song in it was last heard, in Unix milliseconds.
    last_heard: u64,
    /// See [`ActiveMoment::loose`].
    loose: bool,
    /// It plays from a queue of its own, and [`Before`] holds the listener's. False until
    /// the first pick.
    replaced: bool,
    /// While it waits for the first pick: the [`Queue::mark`] when that began.
    since: u64,
    /// Songs disliked in it.
    disliked: Vec<TrackId>,
}

/// The moment that is on.
#[derive(Debug, Clone, PartialEq)]
pub struct ActiveMoment {
    pub kind: MomentKind,
    /// Nothing matched the whole description, so the songs are only close to it.
    pub loose: bool,
}

/// The queue a moment took the place of, exactly as it was. Stored until it is back.
#[derive(Default, Serialize, Deserialize)]
struct Before {
    queue: Queue,
    /// The song it was at played on in the moment.
    heard: bool,
}

/// A playlist's songs, and how well its title fits the description.
#[derive(Clone)]
struct List {
    exact: bool,
    score: f64,
    songs: Vec<Track>,
}

// ---- state ------------------------------------------------------------------------

impl Engine {
    fn stored_moment(&self) -> Option<Active> {
        self.library()
            .setting::<Option<Active>>(MOMENT_KEY)
            .unwrap_or_else(|e| {
                tracing::warn!(error = %e, "couldn't read the moment");
                None
            })
            .flatten()
    }

    fn change_moment<T>(&self, change: impl FnOnce(&mut Option<Active>) -> T) -> Result<T> {
        let _held = lock(&self.inner.moment.state);
        let mut a = self.stored_moment();
        let out = change(&mut a);
        self.library().set_setting(MOMENT_KEY, &a)?;
        Ok(out)
    }

    /// The moment that is on, if any.
    pub fn moment(&self) -> Option<ActiveMoment> {
        if !self.has(Feature::MomentMode) {
            return None;
        }
        let a = self.stored_moment().filter(|a| !is_old(a))?;
        Some(ActiveMoment {
            kind: a.kind,
            loose: a.loose,
        })
    }

    /// Whether the next song the listener plays decides what the moment is.
    pub(crate) fn moment_follows_picks(&self) -> bool {
        matches!(self.moment(), Some(m) if matches!(m.kind, MomentKind::Songs(_)))
    }

    /// The listener picked `songs` to play now, so the queue is emptied for them. Returns
    /// what they had added while the moment waited for its first pick: those are picks
    /// too, and play next.
    pub(crate) fn pick_in_moment(&self, q: &mut Queue, songs: &[Track]) -> Result<Vec<Track>> {
        let mut coming = Vec::new();
        match self.stored_moment().filter(|a| !is_old(a)) {
            Some(mut a) => {
                if let MomentKind::Songs(picks) = &mut a.kind {
                    let waiting = picks.is_empty();
                    let added = if waiting {
                        q.added_since(a.since)
                    } else {
                        Vec::new()
                    };
                    for (t, is_coming) in added {
                        add_picks(picks, std::slice::from_ref(&t));
                        if is_coming && songs.iter().all(|s| s.id != t.id) {
                            coming.push(t);
                        }
                    }
                    add_picks(picks, songs);
                    if waiting {
                        let linked = q.linked_in_moment();
                        self.replace_queue(q, a, false)?;
                        q.relink(linked);
                    } else {
                        self.change_moment(|now| *now = Some(a))?;
                        q.clear(None)?;
                    }
                    // The picks go on until the mode is turned off.
                    q.set_end_behaviour(None, EndBehaviour::Radio)?;
                } else {
                    q.clear(None)?;
                }
                q.set_in_moment(true);
            }
            // It ended meanwhile.
            None => {
                q.clear(None)?;
                q.set_in_moment(false);
            }
        }
        Ok(coming)
    }

    /// Whether the current song of `q`, being heard now, belongs to a moment, so it must
    /// not be written down. One queued in a moment still does when it plays after the mode
    /// ended.
    pub(crate) fn heard_in_moment(&self, q: &Queue) -> bool {
        self.moment().is_some() || q.plays_for_moment()
    }

    /// A song was heard for the moment that is on, if one still is.
    pub(crate) fn keep_moment_going(&self) {
        if self.moment().is_some() {
            self.touch_moment();
        }
    }

    /// What the listener queues from now on belongs to the moment, if one is on.
    pub(crate) fn mark_new_entries(&self) {
        let on = self.has(Feature::MomentMode) && self.stored_moment().is_some();
        lock(&self.inner.queue).set_in_moment(on);
    }

    /// The same for what the app is about to add. Until the first pick the listener's own
    /// queue goes on, and so do its suggestions. Radio from a moment's song stays part of
    /// that moment, also when it has ended.
    pub(crate) fn mark_suggestions(&self, q: &mut Queue, seed: Option<&TrackId>) {
        let on = self.stored_moment().is_some_and(|a| a.replaced);
        let from_moment = seed.is_some_and(|s| {
            let entries = q.snapshot().entries;
            let last = entries.iter().rfind(|e| e.track.id == *s);
            last.is_some_and(|e| e.in_moment)
        });
        q.set_in_moment(on || from_moment);
    }

    /// Changes when a moment's queue takes the place of the listener's, or the other way
    /// round. What was fetched for one must not go into the other.
    pub(crate) fn which_queue(&self) -> u64 {
        self.inner.moment.swaps.load(SeqCst)
    }

    /// The listener chose `entry` to play. If it is from a moment that ran out, that
    /// goes on.
    pub(crate) fn carry_on_old_moment(&self, entry: QueueEntryId) {
        // Chosen while it plays, it starts again. With nothing loaded it goes on from
        // where it was, for example after a restart.
        if lock(&self.inner.play).loaded {
            let mut q = lock(&self.inner.queue);
            if q.current().is_some_and(|e| e.id == entry) {
                q.plays_anew();
            }
        }
        if !self.stored_moment().is_some_and(|a| is_old(&a)) {
            return;
        }
        let entries = lock(&self.inner.queue).snapshot().entries;
        if let Some(e) = entries.iter().find(|e| e.id == entry && e.in_moment) {
            self.touch_moment();
            tracing::debug!(track = %e.track.id, "an old moment goes on");
        }
    }

    fn touch_moment(&self) {
        let touched = self.change_moment(|a| {
            if let Some(a) = a {
                a.last_heard = now_unix_ms();
            }
        });
        if let Err(e) = touched {
            tracing::warn!(error = %e, "couldn't update the moment");
        }
    }

    // ---- dislikes ----

    /// Songs disliked in the moment that is on.
    pub(crate) fn moment_dislikes(&self) -> Vec<TrackId> {
        if self.moment().is_none() {
            return Vec::new();
        }
        self.stored_moment().map_or(Vec::new(), |a| a.disliked)
    }

    /// False when no moment is on, so the dislike is a general one.
    pub(crate) fn dislike_in_moment(&self, id: &TrackId) -> Result<bool> {
        if self.moment().is_none() {
            return Ok(false);
        }
        self.change_moment(|a| match a {
            Some(a) => {
                if !a.disliked.contains(id) {
                    a.disliked.push(id.clone());
                }
                true
            }
            None => false,
        })
    }

    pub(crate) fn undislike_in_moment(&self, id: &TrackId) -> Result<()> {
        if !self.moment_dislikes().contains(id) {
            return Ok(());
        }
        self.change_moment(|a| {
            if let Some(a) = a {
                a.disliked.retain(|d| d != id);
            }
        })
    }

    // ---- ending by itself ----

    /// At start-up, once the queue is restored.
    pub(crate) fn settle_moment(&self) {
        let before = self.before();
        if let Some(b) = &before {
            // Also when the queue itself isn't kept between launches.
            lock(&self.inner.queue).number_after(&b.queue);
        }
        if before.is_some() && self.stored_moment().is_none() {
            // The app was closed while a moment started or ended.
            let ended = lock(&self.inner.queue)
                .current()
                .is_none_or(|e| e.in_moment);
            let done = if ended {
                self.go_back()
            } else {
                self.forget_before()
            };
            if let Err(e) = done {
                tracing::warn!(error = %e, "couldn't finish leaving a moment");
            }
        }
        self.end_old_moment();
        self.mark_new_entries();
    }

    /// A moment from long ago is over, and so are its songs in the queue. Checked at
    /// start-up and, as the app may have stayed open, whenever the listener plays again.
    /// The same goes for one left on by a build that had the feature.
    pub(crate) fn end_old_moment(&self) {
        let over = |a: &Active| is_old(a) || !self.has(Feature::MomentMode);
        if self.stored_moment().as_ref().is_some_and(over)
            && let Err(e) = self.stop_moment()
        {
            tracing::warn!(error = %e, "couldn't end an old moment");
        }
    }

    fn forget_fetched(&self) {
        *lock(&self.inner.moment.fetched) = Fetched::default();
    }
}

impl Active {
    fn new(kind: MomentKind, loose: bool) -> Self {
        Self {
            kind,
            last_heard: now_unix_ms(),
            loose,
            replaced: false,
            since: 0,
            disliked: Vec::new(),
        }
    }
}

fn is_old(a: &Active) -> bool {
    now_unix_ms().saturating_sub(a.last_heard) >= MOMENT_IDLE_MS
}

fn add_picks(picks: &mut Vec<Track>, more: &[Track]) {
    for t in more {
        picks.retain(|p| p.id != t.id);
        picks.push(t.clone());
    }
    picks.drain(..picks.len().saturating_sub(MAX_PICKS));
}

// ---- on and off ---------------------------------------------------------------------

impl Engine {
    fn moment_on(&self) -> Result<u64> {
        if !self.has(Feature::MomentMode) {
            return Err(Error::unsupported("moment mode"));
        }
        // First, or the queue it still has to give back would be overwritten.
        self.end_old_moment();
        Ok(self.inner.moment.turn.fetch_add(1, SeqCst) + 1)
    }

    /// Fails if the listener chose something else while a moment's songs were looked up:
    /// another moment, none, or a song. Next and Play don't call the moment off. Call with
    /// the queue held, before changing it.
    fn still_wanted(&self, turn: u64, request: Request) -> Result<()> {
        if self.inner.moment.turn.load(SeqCst) == turn && lock(&self.inner.play).picked <= request {
            Ok(())
        } else {
            Err(Error::Cancelled)
        }
    }

    fn before(&self) -> Option<Before> {
        self.library()
            .setting::<Option<Before>>(BEFORE_KEY)
            .unwrap_or_else(|e| {
                tracing::warn!(error = %e, "couldn't read the queue from before the moment");
                None
            })
            .flatten()
    }

    fn forget_before(&self) -> Result<()> {
        self.library().set_setting(BEFORE_KEY, &None::<Before>)
    }

    /// Stores moment `a` and empties the queue for it. The listener's own queue is stored
    /// first; if that fails, nothing changes. Switching from one moment to another still
    /// goes back to the queue from before the first.
    fn replace_queue(&self, q: &mut Queue, a: Active, keep_current: bool) -> Result<()> {
        let first = !self.stored_moment().is_some_and(|a| a.replaced);
        if first {
            let before = Before {
                queue: q.without_moment(),
                heard: keep_current && q.current().is_some_and(|e| !e.in_moment),
            };
            self.library().set_setting(BEFORE_KEY, &Some(before))?;
        }
        let entered = self.change_moment(|now| {
            *now = Some(Active {
                replaced: true,
                ..a
            });
        });
        if let Err(e) = entered {
            if first && let Err(e) = self.forget_before() {
                tracing::warn!(error = %e, "couldn't clear the stored queue");
            }
            return Err(e);
        }
        q.start_moment(keep_current);
        self.inner.moment.swaps.fetch_add(1, SeqCst);
        Ok(())
    }

    /// Turns the mode on for a short description and plays. If the words mean nothing or
    /// no songs can be found, nothing changes and the current music goes on.
    pub async fn start_moment_from_words(&self, text: &str) -> Result<()> {
        let request = self.request();
        let turn = self.moment_on()?;
        let m = Moment::understand(text)
            .ok_or_else(|| Error::invalid("name a mood, a style, a language or an artist"))?;
        let lists = self.fetch_moment(&m).await?;
        let songs = self.pick_for_words(&m, &lists, &HashSet::new());
        if songs.is_empty() {
            return Err(Error::NotFound {
                what: format!("songs for \u{201c}{}\u{201d}", m.text),
            });
        }
        let loose = !lists.iter().any(|l| l.exact);
        let (first, rev) = {
            let mut q = lock(&self.inner.queue);
            self.still_wanted(turn, request)?;
            let kind = MomentKind::Words(m.clone());
            self.replace_queue(&mut q, Active::new(kind, loose), false)?;
            q.append_picks(with_reason(&m.text, songs));
            // The moment goes on until it is turned off.
            q.set_end_behaviour(None, EndBehaviour::Radio)?;
            let first = q.current().map(|e| e.id);
            let first = first.map(|e| self.claim(&mut q, e, request)).transpose()?;
            (first, q.revision())
        };
        *lock(&self.inner.moment.fetched) = Fetched {
            lists: Some(lists),
            ..Default::default()
        };
        self.emit(EngineEvent::QueueUpdated { revision: rev });
        if let Some(first) = first {
            // The mode is on either way: a song that won't play is announced by itself.
            if let Err(e) = self.play(first).await {
                tracing::warn!(report = "step", error = %e, "the moment's first song didn't play");
            }
        }
        self.save_session();
        Ok(())
    }

    /// Turns the mode on for songs the listener picks. With none yet, the music goes on
    /// and the next song they play is the first pick. Picking the song that is playing
    /// lets it play on.
    pub async fn start_moment_from_songs(&self, ids: &[TrackId]) -> Result<()> {
        let request = self.request();
        let turn = self.moment_on()?;
        let mut songs = Vec::new();
        for id in ids.iter().take(MAX_PICKS) {
            songs.push(self.track(id).await?);
        }
        let mut active = Active::new(MomentKind::Songs(songs.clone()), false);
        if songs.is_empty() {
            {
                let q = lock(&self.inner.queue);
                self.still_wanted(turn, request)?;
                active.since = q.mark();
                self.change_moment(|a| {
                    active.replaced = a.as_ref().is_some_and(|a| a.replaced);
                    *a = Some(active);
                })?;
            }
            self.forget_fetched();
            self.mark_new_entries();
            return Ok(());
        }
        let (first, plays_on, rev) = {
            let mut q = lock(&self.inner.queue);
            self.still_wanted(turn, request)?;
            let plays_on = q.current().is_some_and(|e| e.track.id == songs[0].id);
            self.replace_queue(&mut q, active, plays_on)?;
            q.append(songs.split_off(usize::from(plays_on)));
            q.set_end_behaviour(None, EndBehaviour::Radio)?;
            let first = q.current().map(|e| e.id).filter(|_| !plays_on);
            let first = first.map(|e| self.claim(&mut q, e, request)).transpose()?;
            (first, plays_on, q.revision())
        };
        self.forget_fetched();
        self.emit(EngineEvent::QueueUpdated { revision: rev });
        if plays_on {
            self.after_queue_change();
        } else if let Some(first) = first
            && let Err(e) = self.play(first).await
        {
            tracing::warn!(report = "step", error = %e, "the moment's first song didn't play");
        }
        self.save_session();
        Ok(())
    }

    /// Turns the mode off and forgets it. The song that is playing finishes; after it the
    /// queue from before goes on or, if nothing is left in it, "Made for you".
    pub fn stop_moment(&self) -> Result<()> {
        let was = {
            // Held so that this can't come between `still_wanted` and what follows it.
            let _q = lock(&self.inner.queue);
            self.inner.moment.turn.fetch_add(1, SeqCst);
            self.change_moment(Option::take)?
        };
        self.forget_fetched();
        match was {
            Some(a) if a.replaced => self.go_back(),
            // Nothing was picked, so the queue was never touched.
            _ => {
                self.mark_new_entries();
                Ok(())
            }
        }
    }

    fn go_back(&self) -> Result<()> {
        let turn = self.inner.moment.turn.load(SeqCst);
        let mut b = self.before().unwrap_or_default();
        // What was blocked during the moment is still in there.
        let blocked = self.blocked();
        b.queue.drop_suggestions(|t| blocked.blocks(t));
        let nothing_follows = self.edit_queue(|q| {
            self.inner.moment.swaps.fetch_add(1, SeqCst);
            Ok(q.go_back_to(b.queue, b.heard))
        })?;
        // Kept until the queue is stored again. Otherwise the next start finishes this.
        if self.save_session() {
            self.forget_before()?;
        }
        if nothing_follows {
            let me = self.clone();
            runtime::spawn(async move {
                let songs = me.made_for_you().await;
                if let Err(e) = me.go_on_with(songs, turn) {
                    tracing::warn!(error = %e, "couldn't leave the moment's queue");
                }
            });
        }
        Ok(())
    }

    /// Puts "Made for you" in place of what the moment `turn` had suggested, unless the
    /// listener has gone on to something else.
    fn go_on_with(&self, songs: Vec<Track>, turn: u64) -> Result<()> {
        let reason = Reason {
            code: "mix".into(),
            text: "Made for you".into(),
            source: "music-recommend".into(),
            algorithm_version: ALGORITHM_VERSION,
        };
        // Blocked while these were loading.
        let blocked = self.blocked();
        let picks = (songs.into_iter())
            .filter(|t| !blocked.blocks(t))
            .map(|t| (t, reason.clone()))
            .collect();
        self.edit_queue(|q| {
            if self.inner.moment.turn.load(SeqCst) == turn && q.plays_for_moment() {
                q.clear_autoplay(None)?;
                q.append_picks(picks);
            }
            Ok(())
        })
    }
}

fn with_reason(what: &str, songs: Vec<Track>) -> Vec<(Track, Reason)> {
    let reason = Reason {
        code: MOMENT_REASON.into(),
        text: format!("For {what}"),
        source: "music-recommend".into(),
        algorithm_version: ALGORITHM_VERSION,
    };
    songs.into_iter().map(|t| (t, reason.clone())).collect()
}

// ---- songs --------------------------------------------------------------------------

impl Engine {
    /// The home row of the moment that is on. None for a moment made of picked songs:
    /// its songs are in the queue.
    pub(crate) async fn moment_shelf(&self) -> Option<Shelf> {
        let MomentKind::Words(m) = self.moment()?.kind else {
            return None;
        };
        let lists = match self.moment_lists(&m).await {
            Ok(l) => l,
            Err(e) => {
                tracing::info!(error = %e, "no songs for the moment's row");
                return None;
            }
        };
        let songs = self.pick_for_words(&m, &lists, &HashSet::new());
        (!songs.is_empty()).then(|| personal("moment", &m.text, songs))
    }

    /// Queues more songs of the moment that is on and returns how many. `None`: the
    /// moment changed or ended meanwhile, so nothing was added.
    pub(crate) async fn continue_moment(&self) -> Result<Option<usize>> {
        let Some(m) = self.moment() else {
            return Ok(None);
        };
        let started_with = m.clone();
        let turn = self.inner.moment.turn.load(SeqCst);
        let entries = lock(&self.inner.queue).snapshot().entries;
        let queued: HashSet<TrackId> = entries.iter().map(|e| e.track.id.clone()).collect();
        let mut picks = match m.kind {
            MomentKind::Words(m) => {
                let lists = self.moment_lists(&m).await?;
                with_reason(&m.text, self.pick_for_words(&m, &lists, &queued))
            }
            // Until there is a pick, the music goes on as usual.
            MomentKind::Songs(picks) if picks.is_empty() => return Ok(Some(0)),
            MomentKind::Songs(mut picks) => {
                // Songs added to the queue since the mode started are picks too.
                let added: Vec<Track> = entries
                    .into_iter()
                    .filter(|e| {
                        e.origin == EntryOrigin::Manual && picks.iter().all(|p| p.id != e.track.id)
                    })
                    .map(|e| e.track)
                    .collect();
                add_picks(&mut picks, &added);
                // One they turned down since doesn't decide what follows, unless it is all
                // there is to go by.
                let disliked = self.moment_dislikes();
                if picks.iter().any(|p| !disliked.contains(&p.id)) {
                    picks.retain(|p| !disliked.contains(&p.id));
                }
                let songs = self.similar_songs(&picks, &queued, SIMILAR_LEN).await?;
                with_reason("the songs you picked", songs)
            }
        };
        // Checked with the queue held: ending the moment clears its songs from the queue
        // after it bumps the turn, so none can slip in behind that.
        let mut q = lock(&self.inner.queue);
        if self.inner.moment.turn.load(SeqCst) != turn || self.moment() != Some(started_with) {
            return Ok(None);
        }
        // Turned down while these were looked up.
        let blocked = self.blocked();
        picks.retain(|(t, _)| !blocked.blocks(t));
        let n = picks.len();
        if n > 0 {
            q.set_in_moment(true);
            q.append_picks(picks);
        }
        Ok(Some(n))
    }

    /// The listener's general taste orders the songs, unless they are for someone else.
    fn pick_for_words(&self, m: &Moment, lists: &[List], skip: &HashSet<TrackId>) -> Vec<Track> {
        let exact = lists.iter().any(|l| l.exact);
        let best = lists.iter().map(|l| l.score).fold(0.0_f64, f64::max);
        let blocked = self.blocked();
        let candidates: Vec<Candidate> = lists
            .iter()
            // If some playlists fit exactly, only those are used, otherwise the closest.
            .filter(|l| if exact { l.exact } else { l.score >= best })
            .flat_map(|l| l.songs.iter().enumerate())
            .filter(|(_, t)| !blocked.blocks(t) && !skip.contains(&t.id))
            .map(|(rank, t)| Candidate {
                track: t.clone(),
                rank,
            })
            .collect();
        let taste = self.taste();
        let signals = if m.for_others {
            Signals::default()
        } else {
            self.signals(&taste).0
        };
        let day = now_unix_ms() / DAY_MS;
        let songs = mix(
            candidates,
            &signals,
            taste.familiar_percent,
            day,
            MOMENT_LEN,
        );
        self.remember(&songs);
        songs
    }

    async fn moment_lists(&self, m: &Moment) -> Result<Vec<List>> {
        if let Some(l) = lock(&self.inner.moment.fetched).lists.clone() {
            return Ok(l);
        }
        let turn = self.inner.moment.turn.load(SeqCst);
        let lists = self.fetch_moment(m).await?;
        if self.inner.moment.turn.load(SeqCst) == turn {
            lock(&self.inner.moment.fetched).lists = Some(lists.clone());
        }
        Ok(lists)
    }

    /// Playlists whose titles fit the description or, when there are none, songs similar
    /// to what a plain search finds.
    async fn fetch_moment(&self, m: &Moment) -> Result<Vec<List>> {
        let searches = m.searches(&self.taste().languages);
        let plain = searches.first().map(|s| s.text.clone()).unwrap_or_default();
        let mut found: Vec<List> = Vec::new();
        let mut first_err = None;
        // The service's own playlists are the better made ones. Listeners' playlists
        // cover what those don't, such as old songs in a smaller language.
        for kind in [SearchKind::Playlists, SearchKind::ListenerPlaylists] {
            let by_listeners = kind == SearchKind::ListenerPlaylists;
            let best = found.iter().map(|l| l.score).reduce(f64::max);
            let mut searches = searches.clone();
            if by_listeners {
                searches.truncate(LISTENER_SEARCHES);
            }
            let results = in_parallel(searches, |s| {
                let (me, m) = (self.clone(), m.clone());
                async move { me.fetch_lists(&m, &s, kind).await }
            });
            for r in results.await {
                match r {
                    // Theirs must fit better to be worth it.
                    Ok(lists) => {
                        found.extend(lists.into_iter().filter(|l| {
                            !by_listeners || l.exact || best.is_none_or(|b| l.score > b)
                        }))
                    }
                    Err(e) => {
                        first_err.get_or_insert(e);
                    }
                }
            }
            if found.iter().any(|l| l.exact) {
                break;
            }
        }
        if !found.is_empty() {
            return Ok(found);
        }
        if let Some(e) = first_err {
            return Err(e);
        }
        let hits = self.find_songs(&plain, 3).await?;
        let mut songs = hits.clone();
        songs.extend(
            self.similar_songs(&hits, &HashSet::new(), MOMENT_LEN)
                .await
                .unwrap_or_default(),
        );
        Ok(vec![List {
            exact: false,
            score: 0.0,
            songs,
        }])
    }

    /// From the first source that has any fitting playlist.
    async fn fetch_lists(&self, m: &Moment, s: &Search, kind: SearchKind) -> Result<Vec<List>> {
        let mut last_err = None;
        let sources = self.registry().sources().filter(|s| {
            let c = s.capabilities();
            c.search && c.playlists
        });
        for src in sources {
            let query = SearchQuery {
                text: s.text.clone(),
                kind,
                continuation: None,
            };
            let page = match limited(src.search(&query)).await {
                Ok(p) => p.items,
                Err(e) => {
                    last_err = Some(e);
                    continue;
                }
            };
            let mut fitting: Vec<_> = page
                .into_iter()
                .filter_map(|i| match i {
                    SearchItem::Playlist(p) => m.fit(s, &p.title).map(|f| (f, p.id)),
                    _ => None,
                })
                .collect();
            // Stable: equally good ones stay in the search's order.
            fitting.sort_by(|(a, _), (b, _)| {
                (b.exact.cmp(&a.exact)).then(b.score.total_cmp(&a.score))
            });
            fitting.truncate(PLAYLISTS_PER_SEARCH);
            let results = in_parallel(fitting, |(fit, id)| {
                let src = src.clone();
                async move {
                    let mut songs = limited(src.playlist_tracks(&id, None)).await?.items;
                    songs.retain(|t| t.duration_ms.is_none_or(|d| d <= LONGEST_SONG_MS));
                    Ok(List {
                        exact: fit.exact,
                        score: fit.score,
                        songs,
                    })
                }
            });
            let mut lists = Vec::new();
            for r in results.await {
                match r {
                    Ok(l) if !l.songs.is_empty() => lists.push(l),
                    Ok(_) => {}
                    Err(e) => last_err = Some(e),
                }
            }
            if !lists.is_empty() {
                return Ok(lists);
            }
        }
        // Finding nothing is an answer too.
        last_err.map_or(Ok(Vec::new()), Err)
    }

    async fn find_songs(&self, text: &str, len: usize) -> Result<Vec<Track>> {
        let mut last_err = Error::NotFound {
            what: format!("songs for \u{201c}{text}\u{201d}"),
        };
        for src in self.registry().sources() {
            let c = src.capabilities();
            if !(c.search && c.radio) {
                continue;
            }
            let query = SearchQuery {
                text: text.into(),
                kind: SearchKind::Tracks,
                continuation: None,
            };
            match limited(src.search(&query)).await {
                Ok(p) => {
                    let found: Vec<Track> = p
                        .items
                        .into_iter()
                        .filter_map(|i| match i {
                            SearchItem::Track(t) => Some(t),
                            _ => None,
                        })
                        .take(len)
                        .collect();
                    if !found.is_empty() {
                        return Ok(found);
                    }
                }
                Err(e) => last_err = e,
            }
        }
        Err(last_err)
    }

    /// The songs closest to all of `picks` together.
    async fn similar_songs(
        &self,
        picks: &[Track],
        skip: &HashSet<TrackId>,
        len: usize,
    ) -> Result<Vec<Track>> {
        let results = in_parallel(picks.to_vec(), |t| {
            let me = self.clone();
            async move { me.similar_to_song(&t).await }
        });
        let (mut lists, mut first_err) = (Vec::new(), None);
        for r in results.await {
            match r {
                Ok(l) => lists.push(l),
                Err(e) => {
                    first_err.get_or_insert(e);
                }
            }
        }
        let blocked = self.blocked();
        for l in &mut lists {
            l.retain(|t| !blocked.blocks(t) && picks.iter().all(|p| p.id != t.id));
        }
        match first_err {
            Some(e) if lists.is_empty() => Err(e),
            _ => {
                let songs = closest(&lists, skip, len);
                self.remember(&songs);
                Ok(songs)
            }
        }
    }

    /// A song's radio. A song from a source without one (a file on the device) is looked
    /// up in a source that has it.
    async fn similar_to_song(&self, t: &Track) -> Result<Vec<Track>> {
        if let Some(l) = lock(&self.inner.moment.fetched).similar.get(&t.id) {
            return Ok(l.clone());
        }
        let mut id = t.id.clone();
        let mut src = self.source_for(id.source()).ok();
        if src.as_ref().is_none_or(|s| !s.capabilities().radio) {
            let text = format!("{} {}", t.title, t.artist_line());
            if let Some(same) = self.find_songs(&text, 1).await?.pop() {
                id = same.id;
                src = Some(self.source_for(id.source())?);
            }
        }
        let src = src.ok_or_else(|| Error::unsupported("similar songs"))?;
        let songs = limited(src.radio(&id, None)).await?.items;
        lock(&self.inner.moment.fetched)
            .similar
            .insert(t.id.clone(), songs.clone());
        Ok(songs)
    }
}

/// Runs one source call with [`SEARCH_TIMEOUT`].
async fn limited<T>(f: impl Future<Output = Result<T>>) -> Result<T> {
    tokio::time::timeout(SEARCH_TIMEOUT, f)
        .await
        .unwrap_or_else(|_| {
            Err(Error::Network {
                message: "the source took too long to answer".into(),
            })
        })
}

#[cfg(test)]
mod tests {
    use music_core::{DeviceId, HostEnv, Os, PlaybackState};

    use super::*;
    use crate::{Listen, Registry};

    fn track(n: &str) -> Track {
        serde_json::from_value(serde_json::json!({
            "id": format!("fake:{n}"), "title": n, "artists": [], "album": null,
            "duration_ms": null, "track_number": null, "disc_number": null, "year": null,
            "isrc": null, "artwork": [], "bpm": null, "loudness_db": null, "explicit": false
        }))
        .unwrap()
    }

    /// The listener's songs `a` and `b`, with `a` playing.
    fn playing(dir: &tempfile::TempDir) -> Engine {
        std::fs::create_dir_all(dir.path().join("data")).unwrap();
        let env = HostEnv {
            os: Os::Linux,
            device_id: DeviceId("test".into()),
            device_name: "test".into(),
            data_dir: dir.path().join("data"),
            cache_dir: dir.path().join("cache"),
            music_root: dir.path().join("music"),
            library_dirs: vec![],
        };
        let (e, _) = Engine::new(env, Registry::new());
        lock(&e.inner.queue).append(vec![track("a"), track("b")]);
        lock(&e.inner.play).state = PlaybackState::Playing;
        e
    }

    /// The current song plays until it counts as heard, and that isn't stored yet.
    fn hear(e: &Engine) -> Listen {
        let entry = lock(&e.inner.queue).current().unwrap().id;
        assert!(
            e.listen(crate::About(None), entry, 0, 1_000_000)
                .unwrap()
                .heard
                .is_none()
        );
        e.listen(crate::About(None), entry, 40_000, 1_040_000)
            .unwrap()
            .heard
            .unwrap()
    }

    fn history(e: &Engine) -> Vec<String> {
        let all = e.library().history(None, 10).unwrap();
        all.iter().map(|l| l.event.track.local().into()).collect()
    }

    #[tokio::test]
    async fn a_moment_that_ends_before_the_listen_is_stored_still_keeps_it_out() {
        let dir = tempfile::tempdir().unwrap();
        let e = playing(&dir);
        // It waits for a first pick, so the listener's own song is heard in it.
        e.start_moment_from_songs(&[]).await.unwrap();
        let (entry, ms, in_moment) = hear(&e);
        e.stop_moment().unwrap();
        e.record_listen(entry, ms, in_moment);
        assert_eq!(history(&e), Vec::<String>::new());
        assert!(e.moment().is_none(), "it doesn't come back either");
    }

    #[tokio::test]
    async fn a_moment_that_starts_before_the_listen_is_stored_does_not_lose_it() {
        let dir = tempfile::tempdir().unwrap();
        let e = playing(&dir);
        let (entry, ms, in_moment) = hear(&e);
        {
            let mut q = lock(&e.inner.queue);
            let m = Active::new(MomentKind::Songs(vec![track("m")]), false);
            e.replace_queue(&mut q, m, false).unwrap();
            q.append(vec![track("m")]);
        }
        e.record_listen(entry, ms, in_moment);
        assert_eq!(
            history(&e),
            ["a"],
            "the song that was heard, not the one on now"
        );
    }
}
