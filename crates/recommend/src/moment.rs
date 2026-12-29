//! Moments: what the listener wants right now, as opposed to their general taste in
//! [`crate::taste`]. A moment comes from a few typed words ("old Malayalam songs for my
//! parents") or from the first songs they pick.
//!
//! The words are understood here, with word lists and rules: no AI model, no network.
//! Songs carry no mood, but playlists are named after one, so a description becomes
//! playlist searches, and what the found titles say decides which ones fit. Words that
//! no list knows (an artist, "ghazal", "Christmas") are searched for as they are.

use std::collections::{HashMap, HashSet};

use music_core::{Track, TrackId};
use serde::{Deserialize, Serialize};

use crate::languages::LANGUAGES;
use crate::vocabulary::{
    ERAS, Entry, FILLER, Kind, MOODS, NOT, OTHERS, REGIONS, SEASONAL, STYLES, places, words,
};
use crate::weights::*;

/// What a description means. Codes are from the vocabulary.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Moment {
    /// As typed, for showing.
    pub text: String,
    pub mood: Option<String>,
    pub style: Option<String>,
    pub era: Option<String>,
    /// Languages, countries and regions.
    pub places: Vec<String>,
    /// Moods, styles and places not wanted ("no rap").
    pub avoid: Vec<String>,
    /// Meaningful words no list knows, searched for as they are.
    pub extra: Vec<String>,
    /// It is for other people ("my parents"): the listener's own taste doesn't count.
    pub for_others: bool,
}

/// Longest vocabulary phrase, in words.
const PHRASE: usize = 3;
/// More typed than this is cut off.
const MAX_WORDS: usize = 40;
const MAX_EXTRA: usize = 4;

fn entry(code: &str) -> Option<(Kind, &'static Entry)> {
    [
        (Kind::Mood, MOODS),
        (Kind::Style, STYLES),
        (Kind::Era, ERAS),
        (Kind::Place, REGIONS),
        (Kind::Place, places()),
    ]
    .into_iter()
    .find_map(|(k, list)| list.iter().find(|e| e.code == code).map(|e| (k, e)))
}

fn lookup(phrase: &str) -> Option<(Kind, &'static Entry)> {
    // A language may also be typed in its own script.
    if let Some(l) = LANGUAGES.iter().find(|l| words(l.native).trim() == phrase) {
        return entry(l.code);
    }
    [
        (Kind::Place, REGIONS),
        (Kind::Place, places()),
        (Kind::Mood, MOODS),
        (Kind::Style, STYLES),
        (Kind::Era, ERAS),
    ]
    .into_iter()
    .find_map(|(k, list)| {
        list.iter()
            .find(|e| e.typed.contains(&phrase) || e.says.contains(&phrase))
            .map(|e| (k, e))
    })
}

/// A word the lists have, spelled slightly wrong: "malyalam", "celebraton".
fn misspelled(word: &str) -> Option<(Kind, &'static Entry)> {
    let allowed = match word.chars().count() {
        0..=5 => return None,
        6..=8 => 1,
        _ => 2,
    };
    [
        (Kind::Place, places()),
        (Kind::Mood, MOODS),
        (Kind::Style, STYLES),
        (Kind::Place, REGIONS),
    ]
    .into_iter()
    .flat_map(|(k, list)| list.iter().map(move |e| (k, e)))
    .flat_map(|(k, e)| e.typed.iter().chain(e.says).map(move |w| (k, e, *w)))
    .filter(|(_, _, w)| w.len() >= 6 && !w.contains(' '))
    .map(|(k, e, w)| (distance(word, w), k, e))
    .filter(|(d, ..)| *d <= allowed)
    .min_by_key(|(d, ..)| *d)
    .map(|(_, k, e)| (k, e))
}

/// Letters to add, remove, change or swap to turn `a` into `b`.
fn distance(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut rows = vec![(0..=b.len()).collect::<Vec<usize>>()];
    for i in 1..=a.len() {
        let mut row = vec![i];
        for j in 1..=b.len() {
            let change = usize::from(a[i - 1] != b[j - 1]);
            let mut d = (rows[i - 1][j] + 1)
                .min(row[j - 1] + 1)
                .min(rows[i - 1][j - 1] + change);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                d = d.min(rows[i - 2][j - 2] + 1);
            }
            row.push(d);
        }
        rows.push(row);
    }
    rows[a.len()][b.len()]
}

impl Moment {
    /// Reads a short description. `None` when it says nothing to go by.
    pub fn understand(text: &str) -> Option<Self> {
        let spaced = words(text);
        let list: Vec<&str> = spaced.split_whitespace().take(MAX_WORDS).collect();
        let mut m = Self {
            text: text.trim().chars().take(200).collect(),
            ..Self::default()
        };
        let mut not = false;
        let mut i = 0;
        while i < list.len() {
            // The longest phrase wins: "house party" is a party, not house music.
            let found = (1..=PHRASE.min(list.len() - i))
                .rev()
                .find_map(|n| lookup(&list[i..i + n].join(" ")).map(|f| (n, f)));
            let word = list[i];
            let known = FILLER.contains(&word) || OTHERS.contains(&word) || NOT.contains(&word);
            let found =
                found.or_else(|| (!known).then(|| misspelled(word)).flatten().map(|f| (1, f)));
            if let Some((n, (kind, e))) = found {
                m.add(kind, e.code, not);
                // "no rap or rock": what follows "or" isn't wanted either.
                not = not && matches!(list.get(i + n), Some(&("or" | "and" | "nor")));
                i += n;
                continue;
            }
            if NOT.contains(&word) {
                not = true;
            } else if OTHERS.contains(&word) {
                m.for_others = true;
                not = false;
            } else if !FILLER.contains(&word) {
                if !not && m.extra.len() < MAX_EXTRA && !m.extra.iter().any(|x| x == word) {
                    m.extra.push(word.into());
                }
                not = false;
            }
            i += 1;
        }
        let nothing = m.mood.is_none()
            && m.style.is_none()
            && m.era.is_none()
            && m.places.is_empty()
            && m.extra.is_empty();
        (!nothing).then_some(m)
    }

    fn add(&mut self, kind: Kind, code: &str, not: bool) {
        if not {
            if !self.avoid.iter().any(|a| a == code) {
                self.avoid.push(code.into());
            }
            return;
        }
        // The first mood mentioned is the one meant; places add up.
        let slot = match kind {
            Kind::Mood => &mut self.mood,
            Kind::Style => &mut self.style,
            Kind::Era => &mut self.era,
            Kind::Place => {
                if !self.places.iter().any(|p| p == code) {
                    self.places.push(code.into());
                }
                return;
            }
        };
        slot.get_or_insert_with(|| code.into());
    }

    fn facets(&self) -> impl Iterator<Item = &'static Entry> + '_ {
        [&self.era, &self.mood, &self.style]
            .into_iter()
            .flatten()
            .filter_map(|c| entry(c).map(|(_, e)| e))
    }

    /// What was understood, to show the listener: "Malayalam", "Old songs", "no rap".
    pub fn understood(&self) -> Vec<String> {
        let name = |c: &String| entry(c).map(|(_, e)| e.name);
        self.places
            .iter()
            .filter_map(name)
            .chain(self.facets().map(|e| e.name))
            .map(String::from)
            .chain(self.extra.iter().map(|w| format!("\u{201c}{w}\u{201d}")))
            .chain(
                self.avoid
                    .iter()
                    .filter_map(name)
                    .map(|n| format!("No {n}")),
            )
            .collect()
    }

    /// The searches to make, given the languages the listener chose in the setup.
    pub fn searches(&self, own: &[String]) -> Vec<Search> {
        let mut parts: Vec<String> = self.facets().map(|e| e.query.to_string()).collect();
        if !self.extra.is_empty() {
            parts.insert(0, self.extra.join(" "));
        }
        let mut texts = vec![parts.join(" ")];
        // Few playlists are named after several things at once, so look for each too.
        if parts.len() > 1 {
            texts.extend(parts);
        }
        if texts == [""] {
            texts = vec!["hits".into()];
        }

        let mut places: Vec<Option<&str>> = Vec::new();
        for p in &self.places {
            // "Indian" starts with the Indian languages this listener listens to.
            if let Some(r) = REGIONS.iter().find(|r| r.code == p) {
                places.extend(
                    own.iter()
                        .map(String::as_str)
                        .filter(|o| r.contains.contains(o) && !self.avoids(o))
                        .take(MOMENT_OWN_LANGUAGES)
                        .map(Some),
                );
            }
            places.push(Some(p));
        }
        if self.places.is_empty() {
            // An artist or an occasion is searched for by itself first.
            if self.extra.is_empty() {
                places.extend(
                    own.iter()
                        .map(String::as_str)
                        .filter(|o| *o != "en" && !self.avoids(o))
                        .take(MOMENT_OWN_LANGUAGES)
                        .map(Some),
                );
            }
            places.push(None);
        }
        let mut out: Vec<Search> = Vec::new();
        for text in &texts {
            for p in &places {
                // English music is what a search finds when no language is named.
                let place = p.filter(|p| *p != "en");
                let text = match place.and_then(entry) {
                    Some((_, e)) => format!("{} {text}", e.query),
                    None => text.clone(),
                };
                if out.iter().all(|s| s.text != text) {
                    out.push(Search {
                        text,
                        place: place.map(Into::into),
                    });
                }
            }
        }
        out.truncate(MOMENT_SEARCHES);
        out
    }

    fn avoids(&self, code: &str) -> bool {
        self.avoid.iter().any(|a| a == code)
    }

    /// How well a playlist found by `search` fits, from its title. `None`: leave it out.
    pub fn fit(&self, search: &Search, title: &str) -> Option<Fit> {
        let title = words(title);
        let extras = self.extra.iter().filter(|w| says(&title, &[w])).count();
        // Rankings of everything, and lists about one artist nobody asked for.
        if title.starts_with(" top 100 ") || (title.starts_with(" presenting ") && extras == 0) {
            return None;
        }
        if SEASONAL
            .iter()
            .any(|w| says(&title, &[w]) && !self.extra.iter().any(|x| x == w))
        {
            return None;
        }
        let avoided = |c: &String| entry(c).is_some_and(|(_, e)| says(&title, e.says));
        if self.avoid.iter().any(avoided) {
            return None;
        }

        let named: Vec<&str> = places()
            .iter()
            .filter(|e| e.code != "en" && says(&title, e.says))
            .map(|e| e.code)
            .collect();
        let in_region =
            |r: &Entry| says(&title, r.says) || named.iter().any(|n| r.contains.contains(n));
        let right_place = match search.place.as_deref() {
            // Nobody asked for another language. With an artist or occasion it can't be
            // known which language is meant, so any will do.
            None => {
                (named.is_empty() && !REGIONS.iter().any(in_region))
                    || (extras > 0 && self.places.is_empty())
            }
            Some(p) => match REGIONS.iter().find(|r| r.code == p) {
                Some(r) => in_region(r),
                None => named.contains(&p),
            },
        };
        if !right_place {
            return None;
        }

        let mut score = extras as f64 * MOMENT_EXTRA;
        let mut exact = extras == self.extra.len();
        for (code, list) in [
            (&self.era, ERAS),
            (&self.mood, MOODS),
            (&self.style, STYLES),
        ] {
            let Some((_, e)) = code.as_deref().and_then(entry) else {
                continue;
            };
            if says(&title, e.says) {
                score += MOMENT_FACET;
            } else {
                exact = false;
                // Naming another mood or decade instead.
                if list.iter().any(|o| says(&title, o.says)) {
                    score -= MOMENT_CLASH;
                }
            }
        }
        // Without a language, a title that says nothing asked for is just any playlist.
        let enough = if search.place.is_some() {
            0.0
        } else {
            MOMENT_FACET
        };
        (exact || score >= enough).then_some(Fit { exact, score })
    }
}

/// Short descriptions that show what can be typed.
pub const EXAMPLES: &[&str] = &[
    "chill hip-hop",
    "celebration",
    "Indian celebration",
    "old songs for my parents",
    "rainy evening",
    "road trip",
    "90s romance",
    "gym, no rap",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Search {
    pub text: String,
    /// The language or region it is about; `None`: no particular one.
    pub place: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fit {
    /// The title names everything the description asks for.
    pub exact: bool,
    pub score: f64,
}

/// Whole words only: "therapy" doesn't say "rap".
fn says(title: &str, any: &[&str]) -> bool {
    any.iter().any(|w| title.contains(&format!(" {w} ")))
}

/// The songs closest to several others at once. Each list holds songs similar to one the
/// listener picked, most similar first. A song near the top of several lists shares more
/// with the picks than one at the top of a single list, so what the picks have in common
/// decides: that is the mood.
pub fn closest(lists: &[Vec<Track>], skip: &HashSet<TrackId>, len: usize) -> Vec<Track> {
    let mut scores: HashMap<&TrackId, (f64, &Track)> = HashMap::new();
    for list in lists {
        let mut seen = HashSet::new();
        for (rank, t) in list.iter().enumerate() {
            if !skip.contains(&t.id) && seen.insert(&t.id) {
                scores.entry(&t.id).or_insert((0.0, t)).0 += 1.0 / (SIMILAR_RANK + rank as f64);
            }
        }
    }
    let mut v: Vec<_> = scores.into_values().collect();
    v.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.id.cmp(&b.1.id)));
    let mut per_artist: HashMap<String, usize> = HashMap::new();
    v.into_iter()
        .map(|(_, t)| t)
        .filter(|t| {
            let Some(lead) = t.artists.first() else {
                return true;
            };
            let n = per_artist.entry(lead.name.to_lowercase()).or_default();
            *n += 1;
            *n <= MAX_PER_ARTIST
        })
        .take(len)
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mix::tests::track;

    fn m(text: &str) -> Moment {
        Moment::understand(text).unwrap()
    }

    fn own(codes: &[&str]) -> Vec<String> {
        codes.iter().map(|c| (*c).into()).collect()
    }

    fn first(text: &str, languages: &[&str]) -> Vec<String> {
        let all = m(text).searches(&own(languages));
        all.into_iter().map(|s| s.text).collect()
    }

    fn fits(text: &str, place: Option<&str>, title: &str) -> Option<bool> {
        let s = Search {
            text: String::new(),
            place: place.map(Into::into),
        };
        m(text).fit(&s, title).map(|f| f.exact)
    }

    #[test]
    fn codes_are_unique_and_words_are_written_as_compared() {
        let mut codes: Vec<_> = LANGUAGES.iter().map(|l| l.code).collect();
        for c in &codes {
            assert!(places().iter().any(|p| p.code == *c), "{c} can be typed");
        }
        codes.clear();
        for e in [MOODS, STYLES, ERAS, REGIONS, places()]
            .into_iter()
            .flatten()
        {
            codes.push(e.code);
            for w in e.typed.iter().chain(e.says) {
                assert_eq!(words(w).trim(), *w);
                assert!(w.split(' ').count() <= PHRASE, "{w}");
            }
        }
        let n = codes.len();
        codes.sort_unstable();
        codes.dedup();
        assert_eq!(codes.len(), n);
        assert!(EXAMPLES.iter().all(|e| Moment::understand(e).is_some()));
    }

    #[test]
    fn descriptions_are_understood() {
        for (text, want) in [
            ("chill hip hop rap", vec!["Chill", "Hip-hop"]),
            (
                "Indian celebration, upbeat songs",
                vec!["Indian", "Celebration"],
            ),
            (
                "my parents only listen to old Malayalam songs",
                vec!["Malayalam", "Old songs"],
            ),
            ("songs from Kerala", vec!["Malayalam"]),
            ("മലയാളം party", vec!["Malayalam", "Celebration"]),
            ("90's bollywood romantic", vec!["Hindi", "90s", "Romance"]),
            ("malyalam celebraton", vec!["Malayalam", "Celebration"]),
            ("house party", vec!["Celebration"]),
            ("k-pop for the gym", vec!["Korean", "Workout"]),
            (
                "gym no rap or rock",
                vec!["Workout", "No Hip-hop", "No Rock"],
            ),
            ("yesudas hits", vec!["“yesudas”"]),
            ("something for a rainy evening", vec!["Chill"]),
        ] {
            assert_eq!(m(text).understood(), want, "{text}");
        }
        assert!(m("old songs for my parents").for_others);
        assert!(!m("chill").for_others);
        for nothing in ["", "  ", "some songs for my parents", "no rap", "!!"] {
            assert_eq!(Moment::understand(nothing), None, "{nothing}");
        }
        // Long or odd input is cut, not refused.
        assert!(m(&"party ä🎉 ".repeat(5_000)).text.chars().count() <= 200);
    }

    #[test]
    fn searches_follow_the_places_or_the_listeners_own_languages() {
        assert_eq!(first("party", &[]), ["party"]);
        assert_eq!(first("party", &["ml", "en"]), ["Malayalam party", "party"]);
        assert_eq!(first("indian party", &[]), ["Indian party"]);
        assert_eq!(
            first("indian party", &["en", "ml", "ko"]),
            ["Malayalam party", "Indian party"]
        );
        assert_eq!(
            first("english chill rap", &["ml"]),
            ["chill hip hop", "chill", "hip hop"]
        );
        assert_eq!(first("tamil", &["ml"]), ["Tamil hits"]);
        assert_eq!(first("yesudas", &["ml"]), ["yesudas"]);
        assert!(first("indian old sad rap", &["ml", "ta", "hi"]).len() <= MOMENT_SEARCHES);
    }

    #[test]
    fn titles_decide_what_fits() {
        let party = "indian party";
        assert_eq!(fits(party, Some("ml"), "Mollywood Party"), Some(true));
        assert_eq!(fits(party, Some("ml"), "Kollywood Kuthu"), None);
        assert_eq!(fits(party, Some("indian"), "Kollywood Kuthu"), Some(true));
        assert_eq!(fits(party, Some("indian"), "Dance Party Hits"), None);
        assert_eq!(fits("party", None, "K-Pop Party Hits"), None);
        assert_eq!(fits("party", None, "'90s Dance Hits"), Some(true));

        let chill = "chill hip hop";
        assert_eq!(fits(chill, None, "Laid-Back Hip Hop"), Some(true));
        assert_eq!(fits(chill, None, "All-Time Hip Hop Hits"), Some(false));
        assert_eq!(fits(chill, None, "Sleeping Therapy Music"), None);
        assert_eq!(fits(chill, None, "Presenting Chill Rap"), None);
        assert_eq!(fits("chill", None, "Chill Christmas"), None);
        assert_eq!(fits("christmas", None, "Chill Christmas"), Some(true));
        assert_eq!(fits("gym no rap", None, "Beast Mode Hip-Hop"), None);

        let sad = "sad malayalam";
        assert_eq!(fits(sad, Some("ml"), "Malayalam Hits 2024"), Some(false));
        assert_eq!(fits(sad, Some("ml"), "Mollywood Party"), None);
        let old = "old malayalam";
        assert_eq!(fits(old, Some("ml"), "Malayalam Hits 2024"), None);
        assert_eq!(
            fits(old, Some("ml"), "Malayalam Retro Essentials"),
            Some(true)
        );
        assert_eq!(
            fits("yesudas", None, "Presenting K. J. Yesudas"),
            Some(true)
        );
        assert_eq!(fits("yesudas", None, "Dance Hits"), None);
    }

    #[test]
    fn what_the_picks_share_comes_first() {
        let list = |ids: &[&str]| -> Vec<Track> { ids.iter().map(|i| track(i, &[i])).collect() };
        let lists = [
            list(&["only-a", "x", "shared"]),
            list(&["only-b", "y", "shared"]),
        ];
        let ids = |skip: &[&str]| -> Vec<String> {
            let skip = skip
                .iter()
                .map(|s| format!("t:{s}").parse().unwrap())
                .collect();
            let got = closest(&lists, &skip, 3);
            got.into_iter().map(|t| t.id.local().to_string()).collect()
        };
        assert_eq!(ids(&[]), ["shared", "only-a", "only-b"]);
        assert_eq!(ids(&["shared"]), ["only-a", "only-b", "x"]);
        let one: Vec<Track> = (0..9).map(|i| track(&i.to_string(), &["same"])).collect();
        assert_eq!(closest(&[one], &HashSet::new(), 9).len(), MAX_PER_ARTIST);
    }
}
