//! Tells whether two entries are the same song: another upload, a remaster, the video of
//! it. Used to keep every version of a banned song out of the suggestions.
//!
//! It goes by the recording code when both have one, else by title and artist. When in
//! doubt it says no: a version that slips through can be banned too, while a good song
//! that silently never comes up would not be noticed.

use std::collections::{HashMap, HashSet};

use music_core::{ArtistId, Track};

/// Describe the upload, not the song.
const UPLOAD: &[&str] = &[
    "official",
    "music",
    "video",
    "audio",
    "lyric",
    "lyrics",
    "lyrical",
    "visualizer",
    "visualiser",
    "full",
    "song",
    "hd",
    "hq",
    "4k",
    "8k",
    "uhd",
    "1080p",
    "720p",
    "explicit",
    "clean",
    "remaster",
    "remastered",
    "version",
    "original",
    "album",
    "single",
    "mono",
    "stereo",
    "digital",
    "with",
    "clip",
    "mv",
];

/// Of [`UPLOAD`], the words that say so on their own. "(Song)" or "(With)" don't.
const UPLOAD_SURE: &[&str] = &[
    "official",
    "video",
    "audio",
    "lyric",
    "lyrics",
    "lyrical",
    "visualizer",
    "visualiser",
    "hd",
    "hq",
    "4k",
    "8k",
    "uhd",
    "1080p",
    "720p",
    "explicit",
    "clean",
    "remaster",
    "remastered",
    "mv",
];

/// Another take of the song. Banning the song covers these; banning one of these leaves
/// the song itself alone.
const TAKE: &[&str] = &[
    "live",
    "remix",
    "mix",
    "edit",
    "acoustic",
    "unplugged",
    "slowed",
    "reverb",
    "sped",
    "lofi",
    "instrumental",
    "karaoke",
    "demo",
    "8d",
];

/// At the end of a title without brackets, longest first.
const ENDINGS: &[&str] = &[
    "official music video",
    "official lyric video",
    "official lyrical video",
    "official video song",
    "official video",
    "official audio",
    "full video song",
    "lyrical video song",
    "lyrical video",
    "lyric video",
    "video song",
    "full song",
];

/// One artist can have several different songs by these names.
const COMMON: &[&str] = &[
    "intro",
    "outro",
    "interlude",
    "prelude",
    "skit",
    "theme",
    "untitled",
];

struct Title {
    /// The song's own name, plain.
    name: String,
    /// What kind of take it is. Empty for the song itself.
    take: String,
    /// The take in full ("live at wembley"), and "clean" for a censored one.
    recording: String,
    /// The film it is from, if the title says.
    film: Option<String>,
}

#[derive(Debug, Clone)]
pub(crate) struct Version {
    take: String,
    pub recording: String,
    pub film: Option<String>,
    artist_ids: HashSet<ArtistId>,
    artist_names: HashSet<String>,
}

/// Songs to recognise in any version.
#[derive(Debug, Clone, Default)]
pub(crate) struct Versions {
    recordings: HashSet<String>,
    by_name: HashMap<String, Vec<Version>>,
}

impl Versions {
    pub fn add(&mut self, t: &Track) {
        self.recordings.extend(recording(t));
        if let Some((name, v)) = version(t) {
            self.by_name.entry(name).or_default().push(v);
        }
    }

    pub fn contain(&self, t: &Track) -> bool {
        if recording(t).is_some_and(|r| self.recordings.contains(&r)) {
            return true;
        }
        if self.by_name.is_empty() {
            return false;
        }
        let Some((name, v)) = version(t) else {
            return false;
        };
        self.by_name.get(&name).is_some_and(|known| {
            known.iter().any(|k| {
                (k.take.is_empty() || k.take == v.take)
                    && (k.film.is_none() || v.film.is_none() || k.film == v.film)
                    && (!k.artist_ids.is_disjoint(&v.artist_ids)
                        || !k.artist_names.is_disjoint(&v.artist_names))
            })
        })
    }
}

pub(crate) fn recording(t: &Track) -> Option<String> {
    let code: String = (t.isrc.as_deref()?.chars())
        .filter(char::is_ascii_alphanumeric)
        .collect();
    (code.len() == 12).then(|| code.to_ascii_uppercase())
}

/// The song's name, plain, and which version of it this is. `None` if the title can't tell
/// songs apart.
pub(crate) fn version(t: &Track) -> Option<(String, Version)> {
    let mut names = HashSet::new();
    for a in &t.artists {
        let whole = a.name.strip_suffix(" - Topic").unwrap_or(&a.name);
        names.insert(plain(whole));
        names.extend(each_artist(whole));
    }
    names.retain(|n| !n.is_empty() && n != "various artists" && n != "unknown artist");
    let title = read_title(&t.title, &names);
    if title.name.is_empty() || COMMON.contains(&title.name.as_str()) {
        return None;
    }
    let v = Version {
        take: title.take,
        recording: title.recording,
        film: title.film,
        artist_ids: t.artists.iter().filter_map(|a| a.id.clone()).collect(),
        artist_names: names,
    };
    Some((title.name, v))
}

/// "A, B & C feat. D" is four artists.
pub(crate) fn each_artist(line: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    for part in line.split_inclusive([',', '&', ';', '/']) {
        let ends = part.ends_with([',', '&', ';', '/']);
        for word in plain(part.trim_end_matches([',', '&', ';', '/'])).split(' ') {
            if matches!(word, "and" | "x" | "feat" | "ft" | "featuring") {
                out.push(String::new());
            } else if let Some(name) = out.last_mut() {
                if !name.is_empty() {
                    name.push(' ');
                }
                name.push_str(word);
            }
        }
        if ends {
            out.push(String::new());
        }
    }
    out
}

fn read_title(raw: &str, artists: &HashSet<String>) -> Title {
    let mut found = Title {
        name: String::new(),
        take: String::new(),
        recording: String::new(),
        film: None,
    };
    let (outside, brackets) = split_brackets(raw);
    let dashed = outside.replace(['–', '—'], "-");
    let mut parts: Vec<&str> = dashed.split(" - ").map(str::trim).collect();
    parts.retain(|p| !p.is_empty());
    if parts.len() > 1 && artists.contains(&plain(parts[0])) {
        parts.remove(0);
    }
    let mut name = Vec::new();
    for (i, p) in parts.iter().enumerate() {
        if i == 0 || !found.describe(p) {
            name.push(without_guests(&plain(p)));
        }
    }
    for b in &brackets {
        if !found.describe(b) {
            name.push(plain(b));
        }
    }
    let name = name.join(" ");
    let mut name = name.trim();
    if let Some(short) = ENDINGS.iter().find_map(|e| name.strip_suffix(e))
        && short.ends_with(' ')
    {
        name = short.trim_end();
    }
    found.name = if name.is_empty() {
        plain(raw)
    } else {
        name.to_owned()
    };
    found
}

impl Title {
    /// Takes in what `part` says about this version. False if it belongs to the name.
    fn describe(&mut self, part: &str) -> bool {
        let text = plain(part);
        let words: Vec<&str> = text.split(' ').filter(|w| !w.is_empty()).collect();
        let Some(first) = words.first() else {
            return true;
        };
        if matches!(*first, "feat" | "ft" | "featuring") || (*first == "with" && words.len() > 1) {
            return true;
        }
        if *first == "from" && words.len() > 1 {
            let film: Vec<&str> = (words[1..].iter().copied())
                .filter(|w| !matches!(*w, "the" | "movie" | "film" | "soundtrack"))
                .collect();
            self.film = Some(film.join(" ")).filter(|f| !f.is_empty());
            return true;
        }
        let year = |w: &str| w.len() == 4 && (w.starts_with("19") || w.starts_with("20"));
        if words.iter().all(|w| UPLOAD.contains(w) || year(w))
            && words.iter().any(|w| UPLOAD_SURE.contains(w))
        {
            if words.contains(&"clean") {
                self.recording.push_str(" clean");
            }
            return true;
        }
        // "Live at Wembley", "Kygo Remix", "Slowed + Reverb", "Radio Edit".
        let last = words[words.len() - 1];
        let known = |w: &&str| TAKE.contains(w) || UPLOAD.contains(w) || year(w);
        if *first == "live"
            || matches!(last, "remix" | "mix" | "edit")
            || (words.iter().any(|w| TAKE.contains(w)) && words.iter().all(known))
        {
            if !self.take.is_empty() {
                self.take.push(' ');
            }
            // Every concert is "live", but each remix is its own.
            self.take
                .push_str(if *first == "live" { "live" } else { &text });
            self.recording.push(' ');
            self.recording.push_str(&text);
            return true;
        }
        false
    }
}

/// "Song feat. Someone" without the guests.
fn without_guests(plain: &str) -> String {
    let words: Vec<&str> = plain.split(' ').collect();
    let end = (words.iter().skip(1))
        .position(|w| matches!(*w, "feat" | "ft" | "featuring"))
        .map_or(words.len(), |i| i + 1);
    words[..end].join(" ")
}

/// The text outside brackets, and what is in each pair.
fn split_brackets(s: &str) -> (String, Vec<String>) {
    let (mut outside, mut inside) = (String::new(), Vec::new());
    let mut open: Vec<String> = Vec::new();
    for c in s.chars() {
        match c {
            '(' | '[' | '{' | '（' | '【' => open.push(String::new()),
            ')' | ']' | '}' | '）' | '】' => {
                if let Some(text) = open.pop() {
                    inside.push(text);
                }
                outside.push(' ');
            }
            _ => open.last_mut().unwrap_or(&mut outside).push(c),
        }
    }
    // Cut off before the bracket closed.
    inside.extend(open);
    (outside, inside)
}

/// Lower case, without punctuation. Marks inside words of Indian and other scripts stay.
pub(crate) fn plain(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\'' | '’' | '‘' | '`' | '\u{200b}'..='\u{200f}' | '\u{feff}' => {}
            '&' => out.push_str(" and "),
            c if c.is_whitespace()
                || c.is_ascii_punctuation()
                || matches!(c, '\u{a1}'..='\u{bf}' | '\u{2010}'..='\u{206f}' | '\u{3000}'..='\u{303f}' | '।' | '॥') =>
            {
                out.push(' ');
            }
            c => out.extend(c.to_lowercase()),
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use music_core::ArtistRef;

    fn song(title: &str, artist: &str) -> Track {
        Track {
            id: "yt:x".parse().unwrap(),
            title: title.into(),
            artists: vec![ArtistRef {
                id: None,
                name: artist.into(),
            }],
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

    fn banned(b: (&str, &str), t: (&str, &str)) -> bool {
        let mut v = Versions::default();
        v.add(&song(b.0, b.1));
        v.contain(&song(t.0, t.1))
    }

    #[test]
    fn other_uploads_of_the_song_are_the_song() {
        for (title, artist) in [
            ("Blinding Lights", "The Weeknd"),
            ("Blinding Lights (Official Video)", "The Weeknd"),
            (
                "The Weeknd - Blinding Lights [Official Audio]",
                "The Weeknd",
            ),
            ("BLINDING LIGHTS - Remastered 2021", "the weeknd"),
            ("Blinding Lights (feat. ROSALÍA)", "The Weeknd, ROSALÍA"),
            ("Blinding Lights ft. Someone", "The Weeknd & Someone"),
            ("Blinding Lights Official Music Video", "The Weeknd - Topic"),
            ("Blinding Lights (Live at Wembley)", "The Weeknd"),
            ("Blinding Lights (Slowed + Reverb)", "The Weeknd"),
            (
                "Blinding Lights (Major Lazer Remix)",
                "The Weeknd x Major Lazer",
            ),
        ] {
            assert!(
                banned(("Blinding Lights", "The Weeknd"), (title, artist)),
                "{title}"
            );
        }
    }

    #[test]
    fn different_songs_stay_apart() {
        for (b, t) in [
            (("Hello", "Adele"), ("Hello", "Lionel Richie")),
            (("Hello", "Adele"), ("Hello Again", "Adele")),
            (("Hello", "Adele"), ("Hello (Part 2)", "Adele")),
            (("Hello, Pt. 1", "Adele"), ("Hello, Pt. 2", "Adele")),
            (("Love Story", "T S"), ("Love Story (T's Version)", "T S")),
            (("Kesariya (Tamil)", "Pritam"), ("Kesariya", "Pritam")),
            (("Intro", "alt-J"), ("Intro", "alt-J")),
            (("Hello", "Various Artists"), ("Hello", "Various Artists")),
            (("🙂", "A"), ("🙃", "A")),
            (
                ("Tum Hi Ho (From \"Aashiqui 2\")", "Arijit Singh"),
                ("Tum Hi Ho (From \"Other\")", "Arijit Singh"),
            ),
        ] {
            assert!(!banned(b, t), "{b:?} {t:?}");
        }
    }

    #[test]
    fn banning_a_take_leaves_the_song() {
        let live = ("Hello (Live)", "Adele");
        assert!(!banned(live, ("Hello", "Adele")));
        assert!(!banned(live, ("Hello (Kygo Remix)", "Adele")));
        assert!(banned(live, ("Hello - Live at Hyde Park", "Adele")));
        assert!(!banned(
            ("Hello (Kygo Remix)", "Adele"),
            ("Hello (Tiësto Remix)", "Adele")
        ));
    }

    #[test]
    fn film_songs_and_other_scripts() {
        let film = ("Tum Hi Ho (From \"Aashiqui 2\")", "Mithoon, Arijit Singh");
        assert!(banned(film, ("Tum Hi Ho", "Arijit Singh")));
        assert!(banned(film, ("Tum Hi Ho - From Aashiqui 2", "Mithoon")));
        assert!(banned(film, ("Tum Hi Ho Full Video Song", "Arijit Singh")));
        assert!(banned(
            ("തുമ്പി വാ", "S. Janaki"),
            ("തുമ്പി വാ (Lyrical Video)", "S Janaki")
        ));
        // Differ only in a vowel sign.
        assert!(!banned(("कल", "A"), ("कला", "A")));
    }

    #[test]
    fn names_that_look_like_a_description_are_kept() {
        assert!(!banned(("Video", "A"), ("Audio", "A")));
        assert!(!banned(("Live", "A"), ("Remix", "A")));
        assert!(banned(("(Untitled Love)", "A"), ("Untitled Love", "A")));
        assert!(!banned(("(Live)", "A"), ("(Official Video)", "A")));
    }

    #[test]
    fn the_recording_code_is_enough() {
        let mut a = song("Name", "A");
        a.isrc = Some("US-UG1-19-04206".into());
        let mut b = song("Namn", "B");
        b.isrc = Some("usug11904206".into());
        let mut v = Versions::default();
        v.add(&a);
        assert!(v.contain(&b));
        b.isrc = Some("".into());
        assert!(!v.contain(&b));
    }
}
