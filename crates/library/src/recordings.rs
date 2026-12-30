//! Tells whether two entries are the same recording. YouTube Music lists many songs more
//! than once, each with its own ID; a like is meant for the song, not for one of them.
//!
//! Stricter than [`crate::versions`]: a live take, a remix, a cover or a music video with
//! an extra scene is a song of its own, which the listener may like or not. When in doubt
//! it says no.

use std::collections::{HashMap, HashSet};

use music_core::{ArtistId, Track, TrackId};

use crate::versions::{self, Version};

/// How much two uploads of one recording may differ in length: silence at the ends, and
/// rounding to full seconds.
const LENGTH_TOLERANCE_MS: u64 = 3_000;

#[derive(Debug, Clone)]
struct Recording {
    id: TrackId,
    code: Option<String>,
    /// `None` if the title can't tell songs apart.
    song: Option<Song>,
    duration_ms: Option<u64>,
}

#[derive(Debug, Clone)]
struct Song {
    name: String,
    version: Version,
    /// Each artist's name. Unlike in [`Version`], never several in one.
    names: HashSet<String>,
    /// Empty unless every artist has one.
    ids: HashSet<ArtistId>,
}

impl Recording {
    fn new(t: &Track) -> Self {
        Self {
            id: t.id.clone(),
            code: versions::recording(t),
            song: versions::version(t).and_then(|(name, version)| Song::new(t, name, version)),
            duration_ms: t.duration_ms.filter(|d| *d > 0),
        }
    }

    fn same(&self, other: &Self) -> bool {
        if self.id == other.id || (self.code.is_some() && self.code == other.code) {
            return true;
        }
        let (Some(a), Some(b)) = (&self.song, &other.song) else {
            return false;
        };
        let film = (&a.version.film, &b.version.film);
        a.name == b.name
            && a.version.recording == b.version.recording
            && !matches!(film, (Some(x), Some(y)) if x != y)
            && match (self.duration_ms, other.duration_ms) {
                (Some(x), Some(y)) => {
                    x.abs_diff(y) <= LENGTH_TOLERANCE_MS
                        // One upload may name the composer too, or leave out a guest.
                        && (nested(&a.names, &b.names) || nested(&a.ids, &b.ids))
                }
                // Some lists come without lengths, so the artists have to agree.
                _ => a.names == b.names || (!a.ids.is_empty() && a.ids == b.ids),
            }
    }
}

impl Song {
    fn new(t: &Track, name: String, version: Version) -> Option<Self> {
        let names: HashSet<String> = (t.artists.iter())
            .flat_map(|a| versions::each_artist(a.name.trim_end_matches(" - Topic")))
            .filter(|n| !n.is_empty())
            .collect();
        if names.is_empty() || names.contains("various artists") || names.contains("unknown artist")
        {
            return None;
        }
        let ids: Option<HashSet<_>> = t.artists.iter().map(|a| a.id.clone()).collect();
        Some(Self {
            name,
            version,
            names,
            ids: ids.unwrap_or_default(),
        })
    }
}

/// Whether one holds all of the other. Nothing is in an empty one.
fn nested<T: Eq + std::hash::Hash>(a: &HashSet<T>, b: &HashSet<T>) -> bool {
    !a.is_empty() && !b.is_empty() && (a.is_subset(b) || b.is_subset(a))
}

/// Songs to recognise in any upload of the same recording, in the order they were added.
#[derive(Debug, Clone, Default)]
pub(crate) struct Recordings {
    all: Vec<Recording>,
    ids: HashSet<TrackId>,
    by_code: HashMap<String, Vec<usize>>,
    by_name: HashMap<String, Vec<usize>>,
}

impl Recordings {
    pub fn add(&mut self, t: &Track) {
        self.push(Recording::new(t));
    }

    /// A song without details: only this very entry is recognised.
    pub fn add_id(&mut self, id: TrackId) {
        self.push(Recording {
            id,
            code: None,
            song: None,
            duration_ms: None,
        });
    }

    fn push(&mut self, r: Recording) {
        let i = self.all.len();
        self.ids.insert(r.id.clone());
        if let Some(code) = &r.code {
            self.by_code.entry(code.clone()).or_default().push(i);
        }
        if let Some(song) = &r.song {
            self.by_name.entry(song.name.clone()).or_default().push(i);
        }
        self.all.push(r);
    }

    pub fn is_empty(&self) -> bool {
        self.all.is_empty()
    }

    /// Whether this very entry was added.
    pub fn has(&self, id: &TrackId) -> bool {
        self.ids.contains(id)
    }

    pub fn contain(&self, t: &Track) -> bool {
        self.has(&t.id) || !self.found(&Recording::new(t)).is_empty()
    }

    /// The added entries that are the same recording as `t`.
    pub fn same_as(&self, t: &Track) -> Vec<TrackId> {
        let found = self.found(&Recording::new(t));
        found.into_iter().map(|i| self.all[i].id.clone()).collect()
    }

    fn found(&self, r: &Recording) -> Vec<usize> {
        let coded = r.code.as_ref().and_then(|c| self.by_code.get(c));
        let named = r.song.as_ref().and_then(|s| self.by_name.get(&s.name));
        let mut found: Vec<usize> = (coded.into_iter().chain(named).flatten())
            .copied()
            .filter(|i| self.all[*i].same(r))
            .collect();
        found.sort_unstable();
        found.dedup();
        found
    }

    /// Every recording once, where its first entry is. Of several entries it is the first
    /// that is `better`, if any.
    pub fn once(&self, better: impl Fn(&TrackId) -> bool) -> Vec<TrackId> {
        let mut out: Vec<(usize, &TrackId)> = Vec::new();
        // Where in `out` each entry of `all` stands.
        let mut place: HashMap<usize, usize> = HashMap::new();
        for (i, r) in self.all.iter().enumerate() {
            let earlier = (self.found(r).into_iter())
                .filter(|j| *j < i)
                .find_map(|j| place.get(&j).copied());
            let Some(at) = earlier else {
                place.insert(i, out.len());
                out.push((i, &r.id));
                continue;
            };
            if !better(out[at].1) && better(&r.id) {
                out[at].1 = &r.id;
            }
        }
        out.into_iter().map(|(_, id)| id.clone()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use music_core::ArtistRef;

    /// An upload: title, artists, seconds (0: not said).
    type Upload<'a> = (&'a str, &'a [&'a str], u64);

    fn song(id: &str, (title, artists, seconds): Upload) -> Track {
        Track {
            id: format!("yt:{id}").parse().unwrap(),
            title: title.into(),
            artists: (artists.iter())
                .map(|a| ArtistRef {
                    id: None,
                    name: (*a).into(),
                })
                .collect(),
            album: None,
            duration_ms: (seconds > 0).then_some(seconds * 1000),
            track_number: None,
            disc_number: None,
            year: None,
            isrc: None,
            artwork: vec![],
            bpm: None,
            loudness_db: None,
            explicit: false,
        }
    }

    fn same(a: Upload, b: Upload) -> bool {
        let one_way = |a, b| {
            let mut r = Recordings::default();
            r.add(&song("a", a));
            r.contain(&song("b", b))
        };
        assert_eq!(one_way(a, b), one_way(b, a), "{a:?} {b:?}");
        one_way(a, b)
    }

    #[test]
    fn uploads_of_one_recording() {
        for (a, b) in [
            // As YouTube Music has them: FrsOnNxIrg8 and m1a_GqJf02M.
            (
                ("God's Plan", &["Drake"][..], 199),
                ("God's Plan", &["Drake"][..], 199),
            ),
            (
                ("God's Plan", &["Drake"], 199),
                ("God’s Plan", &["Drake"], 0),
            ),
            (
                ("Hello", &["Adele"], 295),
                ("Adele - Hello (Official Audio)", &["Adele - Topic"], 297),
            ),
            (
                ("Tum Hi Ho", &["Arijit Singh"], 262),
                (
                    "Tum Hi Ho (From \"Aashiqui 2\")",
                    &["Mithoon", "Arijit Singh"],
                    261,
                ),
            ),
            (("One", &["A", "B"], 200), ("One (feat. B)", &["A, B"], 200)),
            (
                ("One (Live at Wembley)", &["A"], 200),
                ("One - Live at Wembley", &["A"], 201),
            ),
        ] {
            assert!(same(a, b), "{a:?} {b:?}");
        }
    }

    #[test]
    fn other_recordings_of_the_song() {
        let hello = ("Hello", &["Adele"][..], 295);
        for other in [
            ("Hello (Live)", &["Adele"][..], 295),
            ("Hello (Live)", &["Adele"], 0),
            ("Hello (Kygo Remix)", &["Adele"], 295),
            ("Hello (Kygo Remix)", &["Adele", "Kygo"], 295),
            ("Hello (Acoustic)", &["Adele"], 295),
            ("Hello (Instrumental)", &["Adele"], 295),
            ("Hello (Slowed + Reverb)", &["Adele"], 295),
            ("Hello (Clean)", &["Adele"], 295),
            ("Hello (Adele's Version)", &["Adele"], 295),
            ("Hello", &["Somebody Else"], 295),
            ("Hello", &[], 295),
            // The video, with a scene before the song.
            ("Hello (Official Video)", &["Adele"], 367),
            // Without lengths only the same artists will do.
            ("Hello", &["Adele", "Somebody Else"], 0),
        ] {
            assert!(!same(hello, other), "{other:?}");
        }
        // Another concert, another remix, another language of a film song.
        for (a, b) in [
            ("Hello (Live at Wembley)", "Hello (Live in Paris)"),
            ("Hello (Kygo Remix)", "Hello (Tiësto Remix)"),
            ("Hello (From \"One\")", "Hello (From \"Two\")"),
        ] {
            assert!(!same((a, &["Adele"], 295), (b, &["Adele"], 295)), "{a} {b}");
        }
        assert!(!same(
            ("Kesariya", &["Pritam", "Arijit Singh"], 268),
            ("Kesariya", &["Pritam", "Sid Sriram"], 268)
        ));
        let same_id = |a, b| {
            let artists = |names: [&str; 2]| {
                names.map(|n| ArtistRef {
                    // One of them has no page.
                    id: (n == "Pritam").then(|| "yt:p".parse().unwrap()),
                    name: n.into(),
                })
            };
            let (mut x, mut y) = (song("a", hello), song("b", hello));
            x.artists = artists(a).into();
            y.artists = artists(b).into();
            let mut r = Recordings::default();
            r.add(&x);
            r.contain(&y)
        };
        assert!(!same_id(["Pritam", "A"], ["Pritam", "B"]));
        assert!(same_id(["Pritam", "A"], ["A", "Pritam"]));
    }

    #[test]
    fn a_name_many_songs_have_is_only_its_own_entry() {
        assert!(!same(("Intro", &["A"], 60), ("Intro", &["A"], 60)));
        assert!(!same(
            ("One", &["Various Artists"], 60),
            ("One", &["Various Artists"], 60)
        ));
    }

    #[test]
    fn each_recording_is_listed_once() {
        let mut r = Recordings::default();
        r.add(&song("new", ("God's Plan", &["Drake"], 199)));
        r.add(&song("other", ("Hello", &["Adele"], 295)));
        r.add_id("yt:unknown".parse().unwrap());
        r.add(&song("old", ("God's Plan", &["Drake"], 199)));
        let list = |saved: &str| -> Vec<String> {
            let ids = r.once(|id| id.local() == saved);
            ids.iter().map(|i| i.local().to_owned()).collect()
        };
        assert_eq!(list(""), ["new", "other", "unknown"]);
        assert_eq!(list("old"), ["old", "other", "unknown"]);
        let same = r.same_as(&song("third", ("God's Plan", &["Drake"], 198)));
        assert_eq!(same.len(), 2);
    }
}
