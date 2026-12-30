//! Scores candidate songs and mixes familiar with new ones.

use std::collections::{HashMap, HashSet};

use music_core::{ArtistId, Track, TrackId};

use crate::weights::*;

/// A song that could be picked. `rank` is its place in the list it came from.
#[derive(Debug, Clone)]
pub struct Candidate {
    pub track: Track,
    pub rank: usize,
}

/// What we know about the listener's taste, built from their picks, likes and plays.
#[derive(Debug, Clone, Default)]
pub struct Signals {
    artists: HashMap<ArtistId, f64>,
    known: HashSet<TrackId>,
    last_played_days: HashMap<TrackId, f64>,
}

impl Signals {
    pub fn picked(&mut self, artist: &ArtistId) {
        *self.artists.entry(artist.clone()).or_default() += PICKED_ARTIST;
    }

    pub fn liked(&mut self, t: &Track) {
        self.known.insert(t.id.clone());
        self.credit(t, LIKED_SONG);
    }

    pub fn played(&mut self, t: &Track, days_ago: f64) {
        let days = days_ago.max(0.0);
        self.known.insert(t.id.clone());
        self.last_played_days
            .entry(t.id.clone())
            .and_modify(|d| *d = d.min(days))
            .or_insert(days);
        self.credit(t, PLAYED_SONG * 0.5_f64.powf(days / PLAY_HALF_LIFE_DAYS));
    }

    /// Counts against the song's artists. How often the song itself may still come up is
    /// decided by whoever gathers the candidates.
    pub fn disliked(&mut self, t: &Track) {
        self.credit(t, -DISLIKED_SONG);
    }

    /// Shared between the song's artists, so a crowded credit list isn't worth more.
    fn credit(&mut self, t: &Track, weight: f64) {
        let ids: Vec<_> = t.artists.iter().filter_map(|a| a.id.as_ref()).collect();
        for id in &ids {
            *self.artists.entry((*id).clone()).or_default() += weight / ids.len() as f64;
        }
    }

    /// Best-loved artists first; ties by ID, so the order never depends on hashing.
    pub fn top_artists(&self) -> Vec<ArtistId> {
        let mut v: Vec<_> = self.artists.iter().filter(|(_, w)| **w > 0.0).collect();
        v.sort_by(|a, b| b.1.total_cmp(a.1).then_with(|| a.0.cmp(b.0)));
        v.into_iter().map(|(id, _)| id.clone()).collect()
    }

    pub fn knows_artist(&self, id: &ArtistId) -> bool {
        self.artists.get(id).is_some_and(|w| *w > 0.0)
    }

    /// An artist whose songs they disliked more than they liked them.
    pub fn turned_down(&self, id: &ArtistId) -> bool {
        self.artists.get(id).is_some_and(|w| *w < 0.0)
    }

    /// A song they know, or by an artist they like.
    pub fn is_familiar(&self, t: &Track) -> bool {
        self.known.contains(&t.id)
            || t.artists
                .iter()
                .filter_map(|a| a.id.as_ref())
                .any(|a| self.knows_artist(a))
    }

    fn score(&self, c: &Candidate, seed: u64) -> f64 {
        let (dislike, love) = c
            .track
            .artists
            .iter()
            .filter_map(|a| a.id.as_ref())
            .filter_map(|a| self.artists.get(a))
            .fold((0.0_f64, 0.0_f64), |(low, high), w| {
                (low.min(*w), high.max(*w))
            });
        let resting = self
            .last_played_days
            .get(&c.track.id)
            .is_some_and(|d| *d < REST_DAYS);
        // ln: the twentieth play of an artist says less than the second.
        love.ln_1p() - (-dislike).ln_1p() - c.rank as f64 * RANK_STEP
            + jitter(&c.track.id, seed) * JITTER
            - if resting { REST_PENALTY } else { 0.0 }
    }
}

/// Picks up to `len` songs, `familiar_percent` of them familiar, spread evenly. When one
/// side runs out the other fills in. The same inputs always give the same mix; change
/// `seed` (the engine uses the day) for a different one.
pub fn mix(
    candidates: Vec<Candidate>,
    signals: &Signals,
    familiar_percent: u8,
    seed: u64,
    len: usize,
) -> Vec<Track> {
    let mut seen = HashSet::new();
    let mut scored: Vec<(f64, Track)> = candidates
        .into_iter()
        .filter(|c| seen.insert(c.track.id.clone()))
        .map(|c| (signals.score(&c, seed), c.track))
        .collect();
    scored.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.id.cmp(&b.1.id)));
    let (familiar, new): (Vec<_>, Vec<_>) = scored
        .into_iter()
        .map(|(_, t)| t)
        .partition(|t| signals.is_familiar(t));

    let share = f64::from(familiar_percent.min(100)) / 100.0;
    let (mut familiar, mut new) = (familiar.into_iter(), new.into_iter());
    let mut per_artist: HashMap<String, usize> = HashMap::new();
    let mut titles = HashSet::new();
    let mut take = |from: &mut std::vec::IntoIter<Track>| {
        from.find(|t| {
            let lead = t.artists.first().map(|a| a.name.to_lowercase());
            // The same song often exists as both a video and an album track.
            let title = plain_title(&t.title);
            let names = || t.artists.iter().map(|a| a.name.to_lowercase());
            if names().any(|n| titles.contains(&(title.clone(), n))) {
                return false;
            }
            if let Some(lead) = lead {
                let n = per_artist.entry(lead).or_default();
                if *n >= MAX_PER_ARTIST {
                    return false;
                }
                *n += 1;
            }
            titles.extend(names().map(|n| (title.clone(), n)));
            true
        })
    };
    let mut out = Vec::with_capacity(len);
    let mut from_familiar = 0_usize;
    while out.len() < len {
        // Rounded running target, so new songs are spread through the mix.
        let want = (share * (out.len() + 1) as f64).round() as usize;
        let (next, was_familiar) = if from_familiar < want {
            match take(&mut familiar) {
                Some(t) => (Some(t), true),
                None => (take(&mut new), false),
            }
        } else {
            match take(&mut new) {
                Some(t) => (Some(t), false),
                None => (take(&mut familiar), true),
            }
        };
        let Some(t) = next else { break };
        from_familiar += usize::from(was_familiar);
        out.push(t);
    }
    out
}

/// The title without what a second release adds: `Asalayavale (From "Khalifa")` is the
/// same song as `Asalayavale`.
fn plain_title(title: &str) -> String {
    let lower = title.to_lowercase();
    let plain = lower.split(['(', '[']).next().unwrap_or_default().trim();
    // A title that is all brackets keeps them.
    if plain.is_empty() {
        lower
    } else {
        plain.into()
    }
}

/// 0 to 1, from the song and the seed only (FNV-1a, then a SplitMix64 finish).
fn jitter(id: &TrackId, seed: u64) -> f64 {
    let mut z = seed ^ 0xcbf2_9ce4_8422_2325;
    for b in id.source().as_str().bytes().chain(id.local().bytes()) {
        z = (z ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
    }
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    (z >> 11) as f64 / (1_u64 << 53) as f64
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use music_core::ArtistRef;

    /// A song whose artists' IDs are `t:<name>`.
    pub(crate) fn track(id: &str, artists: &[&str]) -> Track {
        Track {
            id: format!("t:{id}").parse().unwrap(),
            title: format!("Song {id}"),
            artists: artists
                .iter()
                .map(|a| ArtistRef {
                    id: Some(aid(a)),
                    name: (*a).into(),
                })
                .collect(),
            album: None,
            duration_ms: None,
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

    fn aid(name: &str) -> ArtistId {
        format!("t:{name}").parse().unwrap()
    }

    /// `n` songs, each by its own artist `<prefix><i % artists>`.
    fn songs(prefix: &str, n: usize, artists: usize) -> Vec<Candidate> {
        (0..n)
            .map(|i| Candidate {
                track: track(
                    &format!("{prefix}{i}"),
                    &[&format!("{prefix}{}", i % artists)],
                ),
                rank: i / artists,
            })
            .collect()
    }

    fn fans_of(prefix: &str, artists: usize) -> Signals {
        let mut s = Signals::default();
        for i in 0..artists {
            s.picked(&aid(&format!("{prefix}{i}")));
        }
        s
    }

    fn familiar(m: &[Track], s: &Signals) -> usize {
        m.iter().filter(|t| s.is_familiar(t)).count()
    }

    #[test]
    fn a_dislike_counts_against_the_artist_but_not_over_many_likes() {
        let mut s = fans_of("fav", 1);
        s.disliked(&track("x", &["no"]));
        assert!(s.turned_down(&aid("no")) && !s.knows_artist(&aid("no")));
        assert_eq!(s.top_artists(), [aid("fav0")]);
        let songs = ["no", "other"].map(|a| Candidate {
            track: track(a, &[a]),
            rank: 0,
        });
        // One dislike makes the artist rarer; it doesn't rule them out.
        let last = (0..200)
            .filter(|seed| mix(songs.to_vec(), &s, 0, *seed, 2)[1].title == "Song no")
            .count();
        assert!((150..200).contains(&last), "{last}");
        for i in 0..5 {
            s.liked(&track(&format!("l{i}"), &["no"]));
        }
        assert!(s.knows_artist(&aid("no")));
    }

    #[test]
    fn keeps_the_familiar_share_and_spreads_new_songs() {
        let s = fans_of("fav", 20);
        let all = || [songs("fav", 60, 20), songs("new", 60, 20)].concat();
        for (percent, want) in [(69, 17), (100, 25), (0, 0), (50, 13)] {
            let m = mix(all(), &s, percent, 1, 25);
            assert_eq!((m.len(), familiar(&m, &s)), (25, want), "{percent}%");
        }
        let m = mix(all(), &s, 69, 1, 25);
        assert!(
            m.windows(3).all(|w| familiar(w, &s) > 0),
            "never 3 new in a row"
        );
    }

    #[test]
    fn a_short_side_is_filled_from_the_other() {
        let s = fans_of("fav", 2);
        let m = mix(
            [songs("fav", 2, 2), songs("new", 40, 20)].concat(),
            &s,
            69,
            1,
            20,
        );
        assert_eq!((m.len(), familiar(&m, &s)), (20, 2));
        assert!(mix(vec![], &s, 69, 1, 20).is_empty());
    }

    #[test]
    fn repeatable_but_different_each_day() {
        let s = fans_of("fav", 20);
        let ids = |seed| {
            mix(songs("fav", 100, 20), &s, 69, seed, 20)
                .into_iter()
                .map(|t| t.id)
                .collect::<Vec<_>>()
        };
        assert_eq!(ids(1), ids(1));
        assert_ne!(ids(1), ids(2));
    }

    #[test]
    fn one_artist_cannot_fill_the_mix_and_versions_count_once() {
        let s = fans_of("fav", 1);
        assert_eq!(
            mix(songs("fav", 30, 1), &s, 69, 1, 20).len(),
            MAX_PER_ARTIST
        );
        let mut twin = track("other-id", &["fav0"]);
        twin.title = "song FAV0 (From \"Film\")".into();
        twin.artists
            .insert(0, track("x", &["composer"]).artists[0].clone());
        let pair = vec![
            Candidate {
                track: track("fav0", &["fav0"]),
                rank: 0,
            },
            Candidate {
                track: twin,
                rank: 0,
            },
        ];
        assert_eq!(mix(pair, &s, 69, 1, 20).len(), 1);
    }

    #[test]
    fn a_song_just_played_rests() {
        let mut s = fans_of("fav", 10);
        s.played(&track("fav0", &["fav0"]), 0.5);
        let m = mix(songs("fav", 10, 10), &s, 100, 1, 9);
        assert!(m.iter().all(|t| t.id.local() != "fav0"));
    }

    #[test]
    fn picks_outweigh_a_play_and_old_plays_fade() {
        let mut s = Signals::default();
        s.played(&track("1", &["old"]), 300.0);
        s.played(&track("2", &["recent"]), 1.0);
        s.picked(&aid("chosen"));
        assert_eq!(s.top_artists(), [aid("chosen"), aid("recent"), aid("old")]);
    }
}
