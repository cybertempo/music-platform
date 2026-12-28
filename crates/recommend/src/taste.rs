//! What the listener told us they like. Stored as one library setting.

use std::collections::HashMap;

use music_core::{Artist, ArtistId, Track};
use serde::{Deserialize, Serialize};

use crate::weights::DEFAULT_FAMILIAR_PERCENT;

/// Where the first-launch setup stands.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SetupStatus {
    /// Not answered yet: offer it.
    #[default]
    Needed,
    /// The listener chose not to; don't offer it again by itself.
    Skipped,
    Done,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Taste {
    pub status: SetupStatus,
    /// Language codes, in the order they were picked.
    pub languages: Vec<String>,
    /// In the order they were picked.
    pub artists: Vec<Artist>,
    pub familiar_percent: u8,
}

impl Default for Taste {
    fn default() -> Self {
        Self {
            status: SetupStatus::Needed,
            languages: Vec::new(),
            artists: Vec::new(),
            familiar_percent: DEFAULT_FAMILIAR_PERCENT,
        }
    }
}

/// The artists heard most in each list of songs, taking one from each list in turn so
/// every language gets a fair share. An artist without an ID can't be picked and is left
/// out. The picture is a song cover until the artist's photo is known.
pub fn popular_artists(lists: &[Vec<Track>], limit: usize) -> Vec<Artist> {
    let mut ranked: Vec<std::vec::IntoIter<Artist>> =
        lists.iter().map(|l| ranked(l).into_iter()).collect();
    let mut out: Vec<Artist> = Vec::new();
    loop {
        let mut any = false;
        for list in &mut ranked {
            // An artist already taken for another language gives way to the next one.
            if let Some(a) = list.find(|a| out.iter().all(|o| o.id != a.id)) {
                any = true;
                out.push(a);
                if out.len() >= limit {
                    return out;
                }
            }
        }
        if !any {
            return out;
        }
    }
}

fn ranked(tracks: &[Track]) -> Vec<Artist> {
    let mut found: Vec<(Artist, f64)> = Vec::new();
    let mut at: HashMap<&ArtistId, usize> = HashMap::new();
    for t in tracks {
        // Film songs credit composers and lyricists as artists too. Sharing each song
        // between its credits keeps a busy lyricist from outranking the singers.
        let share = 1.0 / t.artists.len().max(1) as f64;
        for a in &t.artists {
            let Some(id) = &a.id else { continue };
            match at.get(id) {
                Some(&i) => found[i].1 += share,
                None => {
                    at.insert(id, found.len());
                    found.push((
                        Artist {
                            id: id.clone(),
                            name: a.name.clone(),
                            artwork: t.artwork.clone(),
                        },
                        share,
                    ));
                }
            }
        }
    }
    // Stable: ties keep the playlist's order, which is by popularity.
    found.sort_by(|a, b| b.1.total_cmp(&a.1));
    found.into_iter().map(|(a, _)| a).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mix::tests::track;

    #[test]
    fn older_or_partial_settings_still_load() {
        let t: Taste = serde_json::from_str("{}").unwrap();
        assert_eq!(t, Taste::default());
        assert_eq!(t.familiar_percent, 69);
    }

    #[test]
    fn artists_are_ranked_and_languages_take_turns() {
        let ml = vec![
            track("1", &["a"]),
            track("2", &["b"]),
            track("3", &["b"]),
            track("6", &["a", "x", "y", "shared"]),
        ];
        let ta = vec![track("4", &["shared"]), track("5", &["c"])];
        let names: Vec<_> = popular_artists(&[ml.clone(), ta.clone()], 10)
            .into_iter()
            .map(|a| a.name)
            .collect();
        assert_eq!(names, ["b", "shared", "a", "c", "x", "y"]);
        assert_eq!(popular_artists(&[ml, ta], 2).len(), 2);
        assert!(popular_artists(&[], 5).is_empty());
    }
}
