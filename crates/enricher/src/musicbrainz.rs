//! Song credits from MusicBrainz: who sang, wrote and produced a recording, its
//! first release year, genre and language.
//!
//! Finding the recording: by ISRC when the source gives one (exact), otherwise a
//! search on title and artist that only accepts a strong match (score 90+) whose
//! length is within 3 seconds. Then one lookup with the credits included.

use serde::{Deserialize, Serialize};

use crate::{Enricher, Error, SongQuery, clean_title};

/// What a song's details page shows beyond the source's own data.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Credits {
    /// The MusicBrainz recording, for linking and later lookups.
    pub recording_id: String,
    pub singers: Vec<String>,
    pub composers: Vec<String>,
    pub lyricists: Vec<String>,
    /// Everyone else, as "Name (role)": producers, engineers, players.
    pub credits: Vec<String>,
    pub year: Option<u16>,
    pub genre: Option<String>,
    /// ISO 639-3 code of the words, e.g. `eng`, `mal`.
    pub language: Option<String>,
}

impl Enricher {
    /// Credits for a song, or `None` if MusicBrainz has no confident match.
    pub async fn credits(
        &self,
        q: &SongQuery,
        isrc: Option<&str>,
    ) -> Result<Option<Credits>, Error> {
        let id = match isrc.filter(|i| !i.trim().is_empty()) {
            Some(i) => self.by_isrc(i, q).await?,
            None => None,
        };
        let id = match id {
            Some(id) => Some(id),
            None => self.search(q).await?,
        };
        match id {
            Some(id) => self.lookup(&id).await,
            None => Ok(None),
        }
    }

    async fn mb(
        &self,
        path: &str,
        params: &[(&str, String)],
    ) -> Result<Option<serde_json::Value>, Error> {
        let mut p = params.to_vec();
        p.push(("fmt", "json".to_owned()));
        let url = format!("{}/ws/2/{path}", self.musicbrainz);
        let v = self.get_json(&self.musicbrainz_gate, &url, &p).await?;
        // MusicBrainz answers "busy" with an error object: try again later.
        if let Some(e) = v
            .as_ref()
            .and_then(|v| v.get("error"))
            .and_then(|e| e.as_str())
        {
            return Err(Error::Network(e.to_owned()));
        }
        Ok(v)
    }

    async fn by_isrc(&self, isrc: &str, q: &SongQuery) -> Result<Option<String>, Error> {
        let Some(v) = self.mb(&format!("isrc/{}", isrc.trim()), &[]).await? else {
            return Ok(None);
        };
        let list: IsrcReply =
            serde_json::from_value(v).map_err(|e| Error::Unexpected(e.to_string()))?;
        // Several recordings can share an ISRC; prefer the one closest in length.
        Ok(list
            .recordings
            .into_iter()
            .min_by_key(|r| length_gap(q.duration_ms, r.length).unwrap_or(u64::MAX))
            .map(|r| r.id))
    }

    async fn search(&self, q: &SongQuery) -> Result<Option<String>, Error> {
        let title = clean_title(&q.title);
        if title.is_empty() || q.artist.trim().is_empty() {
            return Ok(None);
        }
        let query = format!(
            "recording:\"{}\" AND artist:\"{}\"",
            lucene(&title),
            lucene(q.artist.trim())
        );
        let Some(v) = self
            .mb("recording", &[("query", query), ("limit", "10".to_owned())])
            .await?
        else {
            return Ok(None);
        };
        let found: SearchReply =
            serde_json::from_value(v).map_err(|e| Error::Unexpected(e.to_string()))?;
        Ok(found
            .recordings
            .into_iter()
            .filter(|r| r.score.unwrap_or(0) >= 90)
            .filter(|r| match length_gap(q.duration_ms, r.length) {
                Some(gap) => gap <= 3000,
                // Without lengths to compare, only an exact title is trusted.
                None => r.title.eq_ignore_ascii_case(&title),
            })
            .min_by_key(|r| length_gap(q.duration_ms, r.length).unwrap_or(0))
            .map(|r| r.id))
    }

    async fn lookup(&self, id: &str) -> Result<Option<Credits>, Error> {
        let inc = "artist-credits+artist-rels+work-rels+work-level-rels+genres".to_owned();
        let Some(v) = self.mb(&format!("recording/{id}"), &[("inc", inc)]).await? else {
            return Ok(None);
        };
        let r: Recording =
            serde_json::from_value(v).map_err(|e| Error::Unexpected(e.to_string()))?;
        Ok(Some(r.into_credits()))
    }
}

fn length_gap(want: Option<u64>, got: Option<u64>) -> Option<u64> {
    Some(want?.abs_diff(got?))
}

/// Escapes Lucene's special characters so a title like `AC/DC` or `"Hello"`
/// searches as text.
fn lucene(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if "+-&|!(){}[]^\"~*?:\\/".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

#[derive(Deserialize)]
struct IsrcReply {
    #[serde(default)]
    recordings: Vec<Found>,
}

#[derive(Deserialize)]
struct SearchReply {
    #[serde(default)]
    recordings: Vec<Found>,
}

#[derive(Deserialize)]
struct Found {
    id: String,
    #[serde(default)]
    title: String,
    length: Option<u64>,
    score: Option<u32>,
}

#[derive(Deserialize)]
struct Recording {
    id: String,
    #[serde(rename = "first-release-date")]
    first_release_date: Option<String>,
    #[serde(rename = "artist-credit", default)]
    artist_credit: Vec<CreditName>,
    #[serde(default)]
    relations: Vec<Relation>,
    #[serde(default)]
    genres: Vec<Genre>,
}

#[derive(Deserialize)]
struct CreditName {
    name: String,
}

#[derive(Deserialize)]
struct Relation {
    #[serde(rename = "type", default)]
    kind: String,
    #[serde(default)]
    attributes: Vec<String>,
    artist: Option<Named>,
    work: Option<Work>,
}

#[derive(Deserialize)]
struct Named {
    name: String,
}

#[derive(Deserialize)]
struct Work {
    language: Option<String>,
    #[serde(default)]
    languages: Vec<String>,
    #[serde(default)]
    relations: Vec<Relation>,
}

#[derive(Deserialize)]
struct Genre {
    name: String,
    #[serde(default)]
    count: u32,
}

fn push(list: &mut Vec<String>, name: &str) {
    if !name.is_empty() && !list.iter().any(|n| n == name) {
        list.push(name.to_owned());
    }
}

impl Recording {
    fn into_credits(self) -> Credits {
        let mut c = Credits {
            recording_id: self.id,
            year: self
                .first_release_date
                .as_deref()
                .and_then(|d| d.get(..4))
                .and_then(|y| y.parse().ok()),
            ..Credits::default()
        };
        // With lead vocals credited, background singers are listed as credits.
        let has_lead = self
            .relations
            .iter()
            .any(|r| r.kind == "vocal" && r.attributes.iter().any(|a| a == "lead vocals"));
        for rel in &self.relations {
            if let Some(a) = &rel.artist {
                let lead = rel.attributes.iter().any(|x| x == "lead vocals");
                match rel.kind.as_str() {
                    "vocal" if lead || !has_lead => push(&mut c.singers, &a.name),
                    "composer" => push(&mut c.composers, &a.name),
                    "lyricist" => push(&mut c.lyricists, &a.name),
                    "writer" => {
                        push(&mut c.composers, &a.name);
                        push(&mut c.lyricists, &a.name);
                    }
                    other => {
                        let kind = other.replace('_', " ");
                        let role = match (other, rel.attributes.as_slice()) {
                            ("instrument", [first, ..]) => first.clone(),
                            ("vocal", attrs) if !attrs.is_empty() => attrs.join(", "),
                            (_, [co]) if co == "co" => format!("co-{kind}"),
                            (_, []) => kind,
                            (_, attrs) => format!("{} {kind}", attrs.join(" ")),
                        };
                        push(&mut c.credits, &format!("{} ({role})", a.name));
                    }
                }
            }
            if let Some(w) = &rel.work {
                if c.language.is_none() {
                    c.language = w
                        .language
                        .clone()
                        .or_else(|| w.languages.first().cloned())
                        .filter(|l| l != "zxx" && l != "mul");
                }
                for wr in &w.relations {
                    let Some(a) = &wr.artist else { continue };
                    match wr.kind.as_str() {
                        "composer" => push(&mut c.composers, &a.name),
                        "lyricist" => push(&mut c.lyricists, &a.name),
                        "writer" => {
                            push(&mut c.composers, &a.name);
                            push(&mut c.lyricists, &a.name);
                        }
                        _ => {}
                    }
                }
            }
        }
        // No vocal credits: the credited artists are the singers.
        if c.singers.is_empty() {
            for a in &self.artist_credit {
                push(&mut c.singers, &a.name);
            }
        }
        c.genre = self
            .genres
            .into_iter()
            .max_by_key(|g| g.count)
            .map(|g| g.name);
        c
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lucene_specials_are_escaped() {
        assert_eq!(lucene("AC/DC: \"Hi\""), "AC\\/DC\\: \\\"Hi\\\"");
    }

    #[test]
    fn a_recording_becomes_credits() {
        let r: Recording = serde_json::from_value(serde_json::json!({
            "id": "rec-1",
            "first-release-date": "2017-01-06",
            "artist-credit": [{"name": "Ed Sheeran"}],
            "genres": [{"name": "pop", "count": 5}, {"name": "dance-pop", "count": 2}],
            "relations": [
                {"type": "producer", "artist": {"name": "Steve Mac"}},
                {"type": "instrument", "attributes": ["guitar"], "artist": {"name": "Ed Sheeran"}},
                {"type": "performance", "work": {
                    "language": "eng",
                    "relations": [
                        {"type": "writer", "artist": {"name": "Ed Sheeran"}},
                        {"type": "composer", "artist": {"name": "Johnny McDaid"}},
                        {"type": "lyricist", "artist": {"name": "Kandi Burruss"}}
                    ]
                }}
            ]
        }))
        .expect("json");
        let c = r.into_credits();
        assert_eq!(c.recording_id, "rec-1");
        assert_eq!(c.year, Some(2017));
        assert_eq!(c.singers, ["Ed Sheeran"]);
        assert_eq!(c.composers, ["Ed Sheeran", "Johnny McDaid"]);
        assert_eq!(c.lyricists, ["Ed Sheeran", "Kandi Burruss"]);
        assert_eq!(c.credits, ["Steve Mac (producer)", "Ed Sheeran (guitar)"]);
        assert_eq!(c.genre.as_deref(), Some("pop"));
        assert_eq!(c.language.as_deref(), Some("eng"));
    }

    #[test]
    fn lead_singers_lead_and_background_singers_are_credited() {
        let r: Recording = serde_json::from_value(serde_json::json!({
            "id": "r",
            "relations": [
                {"type": "vocal", "attributes": ["background vocals"], "artist": {"name": "Tjae Cole"}},
                {"type": "vocal", "attributes": ["lead vocals"], "artist": {"name": "Ed Sheeran"}},
                {"type": "producer", "attributes": ["co"], "artist": {"name": "Ed Sheeran"}},
                {"type": "mix", "attributes": ["assistant"], "artist": {"name": "Geoff Swan"}}
            ]
        }))
        .expect("json");
        let c = r.into_credits();
        assert_eq!(c.singers, ["Ed Sheeran"]);
        assert_eq!(
            c.credits,
            [
                "Tjae Cole (background vocals)",
                "Ed Sheeran (co-producer)",
                "Geoff Swan (assistant mix)"
            ]
        );
    }

    #[test]
    fn vocal_credits_win_over_the_artist_line() {
        let r: Recording = serde_json::from_value(serde_json::json!({
            "id": "rec-2",
            "artist-credit": [{"name": "Gopi Sundar"}],
            "relations": [{"type": "vocal", "attributes": ["lead vocals"], "artist": {"name": "Vijay Yesudas"}}]
        }))
        .expect("json");
        let c = r.into_credits();
        assert_eq!(c.singers, ["Vijay Yesudas"]);
        assert_eq!(c.year, None);
        assert_eq!(c.language, None);
    }
}
