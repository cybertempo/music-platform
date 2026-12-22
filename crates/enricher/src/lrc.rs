//! LRC, the common timed-lyrics format: `[mm:ss.xx] words`, possibly several
//! timestamps per line, plus tags like `[ar: Artist]` that are skipped.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LyricLine {
    pub start_ms: u64,
    pub text: String,
}

/// Parses LRC into lines sorted by time. Lines without a timestamp are skipped;
/// empty timed lines are kept (they mark pauses).
pub fn parse_lrc(s: &str) -> Vec<LyricLine> {
    let mut out = Vec::new();
    for raw in s.lines() {
        let mut rest = raw.trim();
        let mut stamps = Vec::new();
        while let Some(tail) = rest.strip_prefix('[') {
            let Some(end) = tail.find(']') else { break };
            match stamp(&tail[..end]) {
                Some(ms) => stamps.push(ms),
                None if stamps.is_empty() => {
                    // A tag line such as [ar: ...]: nothing to show.
                    stamps.clear();
                    rest = "";
                    break;
                }
                None => break,
            }
            rest = &tail[end + 1..];
        }
        let text = rest.trim().to_owned();
        for ms in stamps {
            out.push(LyricLine {
                start_ms: ms,
                text: text.clone(),
            });
        }
    }
    out.sort_by_key(|l| l.start_ms);
    out
}

/// `mm:ss`, `mm:ss.x`, `mm:ss.xx` or `mm:ss.xxx` to milliseconds.
fn stamp(s: &str) -> Option<u64> {
    let (m, rest) = s.split_once(':')?;
    let (sec, frac) = rest.split_once(['.', ':']).unwrap_or((rest, ""));
    let m: u64 = m.trim().parse().ok()?;
    let sec: u64 = sec.parse().ok()?;
    if sec >= 60 || !frac.chars().all(|c| c.is_ascii_digit()) || frac.len() > 3 {
        return None;
    }
    let frac_ms = match frac.len() {
        0 => 0,
        1 => frac.parse::<u64>().ok()? * 100,
        2 => frac.parse::<u64>().ok()? * 10,
        _ => frac.parse::<u64>().ok()?,
    };
    Some(m * 60_000 + sec * 1000 + frac_ms)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_times_tags_and_repeated_stamps() {
        let s = "[ar: Someone]\n[00:01.50] First\n[00:10.00][01:02.3] Chorus\n[00:05] \nno stamp\n";
        let got = parse_lrc(s);
        let t: Vec<(u64, &str)> = got.iter().map(|l| (l.start_ms, l.text.as_str())).collect();
        assert_eq!(
            t,
            vec![
                (1500, "First"),
                (5000, ""),
                (10_000, "Chorus"),
                (62_300, "Chorus")
            ]
        );
    }

    #[test]
    fn bad_stamps_are_rejected() {
        assert_eq!(stamp("00:61.00"), None);
        assert_eq!(stamp("ab:00"), None);
        assert_eq!(stamp("01:02.1234"), None);
        assert_eq!(stamp("01:02.123"), Some(62_123));
    }
}
