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
    EngineEvent, Error, PlaybackState, PlayerErrorKind, QueueEntryId, Result, TrackId,
};

use crate::{Engine, lock, now_unix_ms, player_error, steps::Token, worth_retrying};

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

/// Playback that got less far than this since the last try didn't get anywhere.
const SAME_PLACE_MS: u64 = 2_000;

/// Lines kept in the journal.
const JOURNAL_LINES: usize = 40;

struct Attempt {
    token: Token,
    track: TrackId,
    wait: Duration,
}

impl Engine {
    /// The player reports that `entry` can't go on. Tries again from the same place, and
    /// ends in `Error` when that keeps failing.
    pub(crate) async fn recover(
        &self,
        entry: QueueEntryId,
        kind: PlayerErrorKind,
        message: String,
    ) -> Result<()> {
        let mut attempt = {
            let q = lock(&self.inner.queue);
            let mut p = lock(&self.inner.play);
            let Some(e) = q.current().filter(|e| e.id == entry && p.loaded) else {
                return Ok(());
            };
            if p.loading {
                // One failure makes the player log several errors ("connection refused",
                // then "failed to open"). They are all about the try already under way.
                self.note(&e.track.id, &format!("also: {message}"));
                return Ok(());
            }
            let track = e.track.id.clone();
            self.note(
                &track,
                &format!(
                    "{kind:?} at {}: {message}{}",
                    clock(p.position_ms),
                    self.stream_problem()
                ),
            );
            let next = (kind != PlayerErrorKind::Decode)
                .then(|| self.next_attempt(&mut p, &track))
                .flatten();
            let Some(attempt) = next else {
                tracing::warn!(%track, ?kind, %message, "player error; giving up");
                self.fail(&mut p, &track, player_error(kind, message));
                return Ok(());
            };
            // What the player still says is about the broken stream.
            p.loading = true;
            p.state = PlaybackState::Buffering;
            p.heard.interrupted();
            self.emit(EngineEvent::PlaybackStateChanged {
                state: PlaybackState::Buffering,
            });
            attempt
        };
        loop {
            tokio::time::sleep(attempt.wait).await;
            if !self.still(attempt.token) {
                return Ok(()); // Something else was chosen meanwhile.
            }
            let prepared = self.prepare(&attempt.track).await;
            if let Err(e) = &prepared {
                if !self.still(attempt.token) {
                    return Ok(());
                }
                self.note(
                    &attempt.track,
                    &format!("looking the song up again failed: {e}"),
                );
                if worth_retrying(e) || matches!(e, Error::Offline) {
                    let next = self.next_attempt(&mut lock(&self.inner.play), &attempt.track);
                    if let Some(next) = next {
                        attempt = next;
                        continue;
                    }
                }
            }
            // Read now: the listener may have moved the slider while they waited.
            let from = lock(&self.inner.play).position_ms;
            // A failure here was announced already, so the player's report was handled.
            let loaded = self
                .commit_load(attempt.token, entry, &attempt.track, prepared, from)
                .await;
            if let Err(e) = loaded {
                tracing::warn!(error = %e, "couldn't get over a player error");
            }
            return Ok(());
        }
    }

    /// Whether the player's "ended" really is a stream cut off long before its end. The
    /// player can't tell the two apart, and going on would skip the rest of the song.
    pub(crate) fn cut_off(&self, entry: QueueEntryId) -> bool {
        let q = lock(&self.inner.queue);
        let p = lock(&self.inner.play);
        if !p.loaded || p.loading || q.current().map(|e| e.id) != Some(entry) {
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

    fn next_attempt(&self, p: &mut crate::PlayState, track: &TrackId) -> Option<Attempt> {
        let n = usize::from(p.retries);
        if n >= self.tries(track) {
            return None;
        }
        p.retries += 1;
        p.recovering_from = p.position_ms;
        Some(Attempt {
            // Same intent, so no new generation: a skip meanwhile supersedes it.
            token: self.token(p),
            track: track.clone(),
            wait: *RECOVERY_DELAYS.get(n)?,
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
