//! Reading AutoEq's published results: the index of measured models, and one
//! model's curve.
//!
//! AutoEq stores how far each headphone is from its target for the rig that measured
//! it ("error"). The error, unlike the raw curve, can be compared across rigs. For
//! crinacle's measurements it publishes only the resulting EQ, which is the same curve
//! upside down (with boosts capped at 6 dB).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::curve::Curve;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Form {
    InEar,
    Earbud,
    OverEar,
}

/// One measurement of a model.
#[derive(Debug, Clone, PartialEq)]
pub struct Measurement {
    /// Path under `results/`, percent-encoded as in the index.
    pub path: String,
    /// Who measured it, for the credit line.
    pub source: String,
    /// Source and rig together. Two measurements from the same rig compare best.
    pub rig: String,
    pub form: Form,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Model {
    pub name: String,
    /// Best first.
    pub measurements: Vec<Measurement>,
}

impl Model {
    pub fn form(&self) -> Form {
        self.measurements[0].form
    }
    pub fn source(&self) -> &str {
        &self.measurements[0].source
    }
}

/// All measured models by name.
#[derive(Debug, Default)]
pub struct Database {
    models: BTreeMap<String, Model>,
}

/// Lower is better. Follows AutoEq's own order (by how far each source strays from
/// the others), shortened: sources not named here come after the ones that are.
fn rank(rig: &str) -> u8 {
    match rig {
        r if r.starts_with("oratory1990/") => 0,
        "crinacle/GRAS 43AG-7 over-ear" | "HypetheSonics/GRAS RA0045 in-ear" => 1,
        "crinacle/711 in-ear" => 2,
        r if r.starts_with("Super Review/") => 3,
        r if r.starts_with("Kuulokenurkka/") => 3,
        r if r.starts_with("HypetheSonics/") => 5,
        r if r.starts_with("Rtings/") => 6,
        r if r.starts_with("Innerfidelity/") || r.starts_with("Headphone.com Legacy/") => 8,
        "crinacle/EARS + 711 over-ear" => 9,
        _ => 4,
    }
}

impl Database {
    /// Parses `results/INDEX.md`: `- [Name](./source/rig/Name) by source on rig`.
    /// Lines that aren't entries are skipped.
    pub fn parse(index: &str) -> Self {
        let mut models: BTreeMap<String, Model> = BTreeMap::new();
        for line in index.lines() {
            let Some((name, rest)) = line.strip_prefix("- [").and_then(|l| l.split_once("](./"))
            else {
                continue;
            };
            // Names hold parentheses, so the link ends at the last ") by ".
            let Some((path, _)) = rest.rsplit_once(") by ") else {
                continue;
            };
            let Some(m) = measurement(path) else { continue };
            models
                .entry(name.to_owned())
                .or_insert_with(|| Model {
                    name: name.to_owned(),
                    measurements: Vec::new(),
                })
                .measurements
                .push(m);
        }
        for m in models.values_mut() {
            m.measurements.sort_by_key(|x| rank(&x.rig));
        }
        Self { models }
    }

    pub fn len(&self) -> usize {
        self.models.len()
    }
    pub fn is_empty(&self) -> bool {
        self.models.is_empty()
    }
    pub fn get(&self, name: &str) -> Option<&Model> {
        self.models.get(name)
    }

    /// Models whose name holds every word of `query`, closest names first.
    pub fn search(&self, query: &str, limit: usize) -> Vec<&Model> {
        let words: Vec<String> = query
            .split_whitespace()
            .map(squash)
            .filter(|w| !w.is_empty())
            .collect();
        if words.is_empty() {
            return Vec::new();
        }
        let mut hits: Vec<_> = self
            .models
            .values()
            .filter_map(|m| {
                let name = squash(&m.name);
                words
                    .iter()
                    .all(|w| name.contains(w.as_str()))
                    .then_some((name.len(), m))
            })
            .collect();
        hits.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.name.cmp(&b.1.name)));
        hits.into_iter().take(limit).map(|(_, m)| m).collect()
    }

    /// Models an output's name probably means, e.g. a Bluetooth name. Only a full
    /// match counts: "Buds Air 8" is never guessed as "Buds Air 5 Pro", because a
    /// different model can sound completely different. Still a guess, so the listener
    /// confirms it: renamed and second-generation devices can share a name.
    pub fn guess(&self, output_name: &str) -> Vec<&Model> {
        let out = tokens(output_name);
        let out = match out.first().map(String::as_str) {
            // Bluetooth LE names of some brands: "LE_WH-1000XM4".
            Some("le") => &out[1..],
            _ => &out[..],
        };
        if out.is_empty() {
            return Vec::new();
        }
        self.models
            .values()
            .filter(|m| {
                let full = tokens(without_notes(&m.name));
                if full == out {
                    return true;
                }
                // The name without its brand ("WH-1000XM4"), possibly after an owner's
                // name ("Dana's AirPods Pro").
                full.len() > 2 && out.ends_with(&full[1..])
            })
            .collect()
    }
}

fn measurement(path: &str) -> Option<Measurement> {
    let parts: Vec<&str> = path.split('/').collect();
    let [source, rig, _] = parts[..] else {
        return None;
    };
    // Paths become URLs; refuse anything that could leave the results folder.
    if parts.iter().any(|p| p.is_empty() || p.starts_with('.')) {
        return None;
    }
    let (source, rig) = (decode(source), decode(rig));
    let form = if rig.ends_with("in-ear") {
        Form::InEar
    } else if rig.ends_with("over-ear") {
        Form::OverEar
    } else if rig.ends_with("earbud") {
        Form::Earbud
    } else {
        return None;
    };
    Some(Measurement {
        path: path.to_owned(),
        rig: format!("{source}/{rig}"),
        source,
        form,
    })
}

/// The best pair of measurements to compare: from the same rig if there is one, as
/// the rig's own quirks then cancel out.
pub fn best_pair<'a>(a: &'a Model, b: &'a Model) -> (&'a Measurement, &'a Measurement) {
    a.measurements
        .iter()
        .find_map(|x| {
            b.measurements
                .iter()
                .find(|y| y.rig == x.rig)
                .map(|y| (x, y))
        })
        .unwrap_or((&a.measurements[0], &b.measurements[0]))
}

/// The curve in a result's CSV: its `error_smoothed` column.
pub fn parse_csv(text: &str) -> Option<Curve> {
    let mut lines = text.lines();
    let header: Vec<&str> = lines.next()?.trim().split(',').collect();
    let hz = header.iter().position(|h| *h == "frequency")?;
    let error = header
        .iter()
        .position(|h| *h == "error_smoothed")
        .or_else(|| header.iter().position(|h| *h == "error"))?;
    let points: Vec<(f64, f64)> = lines
        .filter_map(|l| {
            let cells: Vec<&str> = l.trim().split(',').collect();
            Some((
                cells.get(hz)?.parse().ok()?,
                cells.get(error)?.parse().ok()?,
            ))
        })
        .collect();
    Curve::from_points(&points)
}

/// The curve behind a published `GraphicEQ: 20 -0.2; 21 -0.3; ...` line.
pub fn parse_graphic_eq(text: &str) -> Option<Curve> {
    let body = text.trim().strip_prefix("GraphicEQ:")?;
    let points: Vec<(f64, f64)> = body
        .split(';')
        .filter_map(|p| {
            let (hz, gain) = p.trim().split_once(' ')?;
            Some((hz.parse().ok()?, -gain.trim().parse::<f64>().ok()?))
        })
        .collect();
    Curve::from_points(&points)
}

fn squash(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// Lowercase words, split between letters and digits: "Air6" and "Air 6" are the same.
fn tokens(s: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut last: Option<bool> = None;
    for c in s.chars() {
        if !c.is_alphanumeric() {
            last = None;
            continue;
        }
        let digit = c.is_numeric();
        match out.last_mut() {
            Some(word) if last == Some(digit) => word.extend(c.to_lowercase()),
            _ => out.push(c.to_lowercase().collect()),
        }
        last = Some(digit);
    }
    out
}

/// "WH-1000XM4 (ANC on)" → "WH-1000XM4".
fn without_notes(name: &str) -> &str {
    name.split_once(" (").map_or(name, |(n, _)| n)
}

fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = (b[i] == b'%')
            .then(|| s.get(i + 1..i + 3))
            .flatten()
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        match hex {
            Some(v) => {
                out.push(v);
                i += 3;
            }
            None => {
                out.push(b[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const INDEX: &str = "# Index\nThis is a list.\n\n\
- [Acme One (ANC on)](./Rtings/HMS%20II.3%20over-ear/Acme%20One%20(ANC%20on)) by Rtings on HMS II.3\n\
- [Acme One (ANC on)](./oratory1990/over-ear/Acme%20One%20(ANC%20on)) by oratory1990\n\
- [realme Buds Air 5 Pro](./Filk/in-ear/realme%20Buds%20Air%205%20Pro) by Filk\n\
- [realme Buds Air6 Pro](./Filk/in-ear/realme%20Buds%20Air6%20Pro) by Filk\n\
- [Apple AirPods Pro](./crinacle/711%20in-ear/Apple%20AirPods%20Pro) by crinacle on 711\n\
- [Sony WH-1000XM4](./crinacle/GRAS%2043AG-7%20over-ear/Sony%20WH-1000XM4) by crinacle on GRAS 43AG-7\n\
- [Evil](./../../over-ear/x) by nobody\n";

    fn names(v: Vec<&Model>) -> Vec<&str> {
        v.iter().map(|m| m.name.as_str()).collect()
    }

    #[test]
    fn reads_the_index_with_the_best_source_first() {
        let db = Database::parse(INDEX);
        assert_eq!(db.len(), 5);
        let m = db.get("Acme One (ANC on)").unwrap();
        assert_eq!(m.source(), "oratory1990");
        assert_eq!(m.form(), Form::OverEar);
        assert_eq!(m.measurements[1].rig, "Rtings/HMS II.3 over-ear");
        assert!(db.get("Evil").is_none());
    }

    #[test]
    fn search_ignores_spacing_and_case() {
        let db = Database::parse(INDEX);
        assert_eq!(
            names(db.search("REALME air 6", 5)),
            ["realme Buds Air6 Pro"]
        );
        assert_eq!(names(db.search("wh1000 xm4", 5)), ["Sony WH-1000XM4"]);
        assert!(db.search("  ", 5).is_empty());
    }

    #[test]
    fn guesses_only_the_same_model() {
        let db = Database::parse(INDEX);
        assert_eq!(
            names(db.guess("realme Buds Air 6 Pro")),
            ["realme Buds Air6 Pro"]
        );
        assert_eq!(names(db.guess("LE_WH-1000XM4")), ["Sony WH-1000XM4"]);
        assert_eq!(names(db.guess("Dana's AirPods Pro")), ["Apple AirPods Pro"]);
        assert_eq!(names(db.guess("Acme One")), ["Acme One (ANC on)"]);
        assert!(db.guess("realme Buds Air 8").is_empty());
        assert!(db.guess("Pro").is_empty());
        assert!(db.guess("").is_empty());
    }

    #[test]
    fn both_published_formats_give_the_same_curve() {
        let csv: String = std::iter::once("frequency,raw,error,error_smoothed\n".to_owned())
            .chain((0..60).map(|i| {
                let f = 20.0 * 2f64.powf(f64::from(i) / 6.0);
                format!("{f},0,9,{}\n", f64::from(i) / 10.0)
            }))
            .collect();
        let eq: Vec<String> = (0..60)
            .map(|i| {
                let f = 20.0 * 2f64.powf(f64::from(i) / 6.0);
                format!("{f} {}", -f64::from(i) / 10.0)
            })
            .collect();
        let a = parse_csv(&csv).unwrap();
        let b = parse_graphic_eq(&format!("GraphicEQ: {}", eq.join("; "))).unwrap();
        assert!(a.zip(&b, |x, y| (x - y).abs()).max() < 1e-9);
        assert!(parse_csv("<html>404</html>").is_none());
        assert!(parse_graphic_eq("404: Not Found").is_none());
    }

    #[test]
    fn prefers_two_measurements_from_the_same_rig() {
        let db = Database::parse(
            "- [A](./oratory1990/over-ear/A) by oratory1990\n\
             - [A](./Super%20Review/over-ear/A) by Super Review\n\
             - [B](./Super%20Review/over-ear/B) by Super Review\n",
        );
        let (a, b) = best_pair(db.get("A").unwrap(), db.get("B").unwrap());
        assert_eq!(
            (a.source.as_str(), b.source.as_str()),
            ("Super Review", "Super Review")
        );
    }
}
