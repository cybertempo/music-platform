//! Playback problems: getting over them, and noting them for the crash report.
//!
//! The player gives up on a song when its stream stops coming: a tunnel, a lift, a
//! phone changing from Wi-Fi to mobile data. Pressing play again usually works, so the
//! engine does that by itself, waiting a little longer each time, and goes on from where
//! the music stopped.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use music_core::{
    EngineEvent, Error, PlaybackState, PlayerCommand, PlayerErrorKind, QueueEntryId, Result,
    TrackId,
};

use tokio::time::Instant;

use crate::steps::Token;
use crate::{About, Engine, PlayState, lock, now_unix_ms, player_error, worth_retrying};

/// The waits before each try. The first is only long enough for the rest of the
/// player's messages about the same failure to arrive; the later ones outlast a short
/// loss of signal.
pub const RECOVERY_DELAYS: [Duration; 4] = [
    Duration::from_millis(250),
    Duration::from_secs(2),
    Duration::from_secs(5),
    Duration::from_secs(10),
];

/// After this much more music the trouble is over, and the next one gets all its tries.
pub(crate) const RECOVERED_AFTER_MS: u64 = 10_000;

/// A stream that ends with more than this left to play was cut off.
const CUT_OFF_MS: u64 = 10_000;

/// The player reports its place about once a second, so when a song ends its last place is
/// less than this from the end. While a broken stream is being loaded again, an end further
/// away isn't the song's: loading it again loses nothing.
const END_MS: u64 = 2_000;

/// Playback that got less far than this since the last try didn't get anywhere.
const SAME_PLACE_MS: u64 = 2_000;

/// Lines kept in the journal.
const JOURNAL_LINES: usize = 40;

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
            Self::Loaded => "loaded again",
            Self::CutOff => "the buffer ran out",
            Self::Dropped => "try dropped",
            Self::Paused => "try cancelled: paused",
            Self::Superseded => "try cancelled: something else was chosen",
            Self::GaveUp => "no tries left",
        }
    }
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

struct Attempt {
    recovery: Recovery,
    track: TrackId,
    wait: Duration,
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
            self.note(
                &track,
                &format!(
                    "{kind:?} at {}: {message}{}",
                    clock(p.position_ms),
                    self.stream_problem()
                ),
            );
            if kind != PlayerErrorKind::Decode && !p.wants_playing {
                // Nobody waits for it. Play loads it again.
                self.park(&mut p);
                return Ok(());
            }
            if kind != PlayerErrorKind::Decode && p.pace.playing() {
                Err(self.begin(&mut p, false))
            } else {
                let next = (kind != PlayerErrorKind::Decode)
                    .then(|| self.next_attempt(&mut p, &track))
                    .flatten();
                let Some(attempt) = next else {
                    tracing::warn!(%track, ?kind, %message, "player error; giving up");
                    self.fail(&mut p, &track, player_error(kind, message));
                    return Ok(());
                };
                Ok(attempt)
            }
        };
        let watched = match first {
            Ok(attempt) => return self.reload(entry, attempt).await,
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
            match self.next_attempt(&mut p, &track) {
                Some(attempt) => break attempt,
                None => {
                    self.fail(&mut p, &track, player_error(kind, message));
                    return Ok(());
                }
            }
        };
        drop(work);
        self.reload(entry, attempt).await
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

    async fn reload(&self, entry: QueueEntryId, mut attempt: Attempt) -> Result<()> {
        let mut work = AtWork {
            engine: self,
            recovery: attempt.recovery,
        };
        loop {
            tokio::time::sleep(attempt.wait).await;
            if !self.in_hand(attempt.recovery) {
                return Ok(());
            }
            self.inner.registry.links().forget(&attempt.track);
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
                if (worth_retrying(e) || matches!(e, Error::Offline))
                    && let Some(next) = self.next_attempt(&mut p, &attempt.track)
                {
                    attempt = next;
                    work.recovery = attempt.recovery;
                    continue;
                }
            }
            // A failure here was announced already, so the player's report was handled.
            let loaded = self
                .commit_load(
                    Claim::Recovery(attempt.recovery),
                    entry,
                    &attempt.track,
                    prepared,
                )
                .await;
            if let Err(e) = loaded {
                tracing::warn!(error = %e, "couldn't get over a player error");
            }
            return Ok(());
        }
    }

    fn in_hand(&self, r: Recovery) -> bool {
        lock(&self.inner.play).recovery == Some(r)
    }

    /// Ends what is being done about the trouble. This is the only place that does.
    pub(crate) fn settle(&self, p: &mut PlayState, outcome: Outcome) -> Option<Recovery> {
        let over = p.recovery.take()?;
        self.inner.journal.add(outcome.as_str());
        Some(over)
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
        if !p.recovery.is_some_and(|r| r.reloading) {
            return false;
        }
        p.ended_meanwhile = true;
        self.came_back(p)
    }

    fn came_back(&self, p: &mut PlayState) -> bool {
        if p.pace.left || !p.recovery.is_some_and(|r| r.reloading) {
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
            p.retries = p.retries.saturating_sub(1);
        }
        ended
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
        let again = p.retries > 0 && p.position_ms < p.recovering_from + SAME_PLACE_MS;
        short && (!again || self.inner.media.recent_problem().is_some())
    }

    /// The next try, if there is one left. What the player says from here on is about the
    /// broken stream.
    fn next_attempt(&self, p: &mut PlayState, track: &TrackId) -> Option<Attempt> {
        let n = usize::from(p.retries);
        if n >= self.tries(track) {
            return None;
        }
        let wait = *RECOVERY_DELAYS.get(n)?;
        p.retries += 1;
        p.recovering_from = p.position_ms;
        p.loading = true;
        p.heard.interrupted();
        if p.state != PlaybackState::Buffering {
            p.state = PlaybackState::Buffering;
            self.emit(EngineEvent::PlaybackStateChanged {
                state: PlaybackState::Buffering,
            });
        }
        Some(Attempt {
            recovery: self.begin(p, true),
            track: track.clone(),
            wait,
        })
    }

    /// A file on this device doesn't get better by waiting.
    fn tries(&self, track: &TrackId) -> usize {
        if track.source().as_str() == "local" || self.saved_file(track).is_some() {
            1
        } else {
            RECOVERY_DELAYS.len()
        }
    }

    /// Why the stream behind the player broke, if that is known.
    fn stream_problem(&self) -> String {
        self.inner
            .media
            .recent_problem()
            .map(|m| format!(" (stream: {m})"))
            .unwrap_or_default()
    }

    /// Notes a problem with `track`, without saying which song it is.
    pub(crate) fn note(&self, track: &TrackId, line: &str) {
        let mut line = line.to_owned();
        // Replacing a very short id would garble the text; real ones are longer.
        if track.local().len() >= 6 {
            line = line.replace(track.local(), "<song>");
        }
        self.inner.journal.add(&line);
    }
}

/// `83456` → `1:23`
fn clock(ms: u64) -> String {
    format!("{}:{:02}", ms / 60_000, ms / 1000 % 60)
}

/// The last playback problems, one `<unix ms> <what happened>` line each, in
/// `<data>/crash/playback.txt`. It stays on the device, and is part of the crash report
/// the listener can copy. Songs aren't named and links and file names are left out.
pub(crate) struct Journal {
    file: PathBuf,
    turn: Mutex<()>,
}

impl Journal {
    pub(crate) fn new(data_dir: &Path) -> Self {
        Self {
            file: data_dir.join("crash").join("playback.txt"),
            turn: Mutex::new(()),
        }
    }

    fn add(&self, line: &str) {
        let _turn = lock(&self.turn);
        if let Err(e) = self.write(&private(line)) {
            tracing::debug!(error = %e, "couldn't note a playback problem");
        }
    }

    fn write(&self, line: &str) -> std::io::Result<()> {
        if let Some(dir) = self.file.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let old = std::fs::read_to_string(&self.file).unwrap_or_default();
        let mut lines: Vec<&str> = old.lines().collect();
        let new = format!("{} {line}", now_unix_ms());
        lines.push(&new);
        let from = lines.len().saturating_sub(JOURNAL_LINES);
        let mut f = std::fs::File::create(&self.file)?;
        f.write_all((lines[from..].join("\n") + "\n").as_bytes())
    }
}

/// Without links (they carry signatures) and file names, on one line, not too long.
fn private(line: &str) -> String {
    let mut out = Vec::new();
    for w in line.split_whitespace() {
        if WEB.iter().any(|scheme| w.contains(scheme)) {
            out.push("<link>");
        } else if w
            .trim_start_matches(|c: char| !c.is_alphanumeric() && c != '/')
            .starts_with('/')
            || w.contains(":\\")
            || w.contains("://")
        {
            // A file name may hold spaces and quotes, so nobody can tell where it ends.
            out.push("<file>");
            break;
        } else {
            out.push(w);
        }
    }
    out.join(" ").chars().take(300).collect()
}

/// Links that hold no spaces.
const WEB: [&str; 4] = ["http://", "https://", "tcp://", "tls://"];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_private_is_noted() {
        assert_eq!(
            private("Failed to open https://rr3.googlevideo.com/x?sig=SECRET\n now"),
            "Failed to open <link> now"
        );
        for file in [
            "'/storage/emulated/0/Music/Don't Stop.flac'",
            "file:///sdcard/My Song.mp3",
            r"C:\Users\me\My Song.mp3",
            "/data/My Song.mp3",
        ] {
            assert_eq!(private(&format!("can't open {file}")), "can't open <file>");
        }
        assert_eq!(private(&"é".repeat(1000)).chars().count(), 300);
    }

    #[test]
    fn the_journal_keeps_the_newest() {
        let dir = tempfile::tempdir().expect("tempdir");
        let j = Journal::new(dir.path());
        for i in 0..100 {
            j.add(&format!("problem {i}"));
        }
        let text = std::fs::read_to_string(dir.path().join("crash/playback.txt")).expect("read");
        assert_eq!(text.lines().count(), JOURNAL_LINES);
        assert!(text.trim_end().ends_with(" problem 99"));
    }
}
