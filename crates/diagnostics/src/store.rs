//! What is remembered, and its two files.

use std::collections::{HashMap, VecDeque};
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::{
    Category, DEFAULT_LIMIT, Incident, MAX_INCIDENTS, MAX_LIMIT, MIN_LIMIT, SAME_WITHIN_MS, Step,
};

/// Size of `events.log` before its older half goes. Hours of listening fit.
const LOG_BYTES: usize = 48 * 1024;
/// Room for the brackets and names around the incidents in the file.
const FRAME: u64 = 256;

pub(crate) struct Store {
    dir: PathBuf,
    /// The oldest first.
    pub(crate) incidents: Vec<Incident>,
    steps: VecDeque<Step>,
    log: Option<std::fs::File>,
    log_bytes: usize,
    next_id: u64,
    pub(crate) limit: u64,
    pub(crate) cleared_at: u64,
}

/// `incidents.json`. Incidents are read one by one, so one that can't be read (an older
/// or newer app wrote it) doesn't cost the others.
#[derive(Serialize, Deserialize)]
struct File<T> {
    version: u32,
    limit: u64,
    #[serde(default)]
    cleared_at: u64,
    incidents: Vec<T>,
}

fn bytes(i: &Incident) -> u64 {
    serde_json::to_string(i).map_or(0, |s| s.len() as u64 + 1)
}

impl Store {
    pub(crate) fn open(dir: &Path) -> Self {
        let _ = std::fs::create_dir_all(dir);
        let read = std::fs::read(dir.join("incidents.json"))
            .ok()
            .and_then(|b| serde_json::from_slice::<File<serde_json::Value>>(&b).ok());
        let (limit, cleared_at, incidents) = read.map_or((DEFAULT_LIMIT, 0, Vec::new()), |f| {
            let known = f.incidents.into_iter();
            let known = known.filter_map(|v| serde_json::from_value(v).ok());
            (
                f.limit.clamp(MIN_LIMIT, MAX_LIMIT),
                f.cleared_at,
                known.collect(),
            )
        });
        let mut s = Self {
            dir: dir.into(),
            next_id: incidents.iter().map(|i: &Incident| i.id).max().unwrap_or(0) + 1,
            incidents,
            steps: VecDeque::new(),
            log: None,
            log_bytes: 0,
            limit,
            cleared_at,
        };
        let log = std::fs::read(s.log_path()).unwrap_or_default();
        s.steps = String::from_utf8_lossy(&log)
            .lines()
            .filter_map(parse)
            .collect();
        s.rewrite_log();
        s
    }

    fn log_path(&self) -> PathBuf {
        self.dir.join("events.log")
    }

    // ---- steps ---------------------------------------------------------------

    pub(crate) fn add_step(&mut self, s: Step) {
        let line = line(&s);
        self.steps.push_back(s);
        self.log_bytes += line.len();
        if self.log_bytes > LOG_BYTES {
            while self.log_bytes > LOG_BYTES / 2 {
                let Some(old) = self.steps.pop_front() else {
                    break;
                };
                self.log_bytes -= self::line(&old).len();
            }
            self.rewrite_log();
        } else if let Some(f) = &mut self.log {
            let _ = f.write_all(line.as_bytes());
        }
    }

    fn rewrite_log(&mut self) {
        let text: String = self.steps.iter().map(line).collect();
        self.log_bytes = text.len();
        self.log = None; // Windows can't replace a file that is open.
        let path = self.log_path();
        replace(&path, &text);
        self.log = std::fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(path)
            .ok();
    }

    /// The steps from `from` to `to`.
    pub(crate) fn steps(&self, from: u64, to: u64) -> VecDeque<Step> {
        let within = self.steps.iter().filter(|s| (from..=to).contains(&s.at));
        within.cloned().collect()
    }

    // ---- incidents -----------------------------------------------------------

    pub(crate) fn add(&mut self, mut new: Incident) -> u64 {
        if new.category != Category::Playback {
            let same = self.incidents.iter_mut().rev().find(|i| {
                i.category == new.category && i.component == new.component && i.code == new.code
            });
            if let Some(i) = same.filter(|i| new.at.saturating_sub(i.last_at) < SAME_WITHIN_MS) {
                i.count = i.count.saturating_add(1);
                i.last_at = new.last_at;
                return i.id;
            }
        }
        new.id = self.next_id;
        self.next_id += 1;
        self.incidents.push(new);
        self.trim();
        self.next_id - 1
    }

    /// Makes room by dropping the oldest of whatever there is most of, so that one noisy
    /// part of the app doesn't push out everything else.
    fn trim(&mut self) {
        let room = self.limit - LOG_BYTES as u64 - FRAME;
        let mut sizes: Vec<u64> = self.incidents.iter().map(bytes).collect();
        while self.incidents.len() > MAX_INCIDENTS || sizes.iter().sum::<u64>() > room {
            let mut many: HashMap<u8, usize> = HashMap::new();
            for i in &self.incidents {
                *many.entry(i.category as u8).or_default() += 1;
            }
            let Some((most, _)) = many.into_iter().max_by_key(|(c, n)| (*n, *c)) else {
                return;
            };
            let Some(at) = self.incidents.iter().position(|i| i.category as u8 == most) else {
                return;
            };
            self.incidents.remove(at);
            sizes.remove(at);
        }
    }

    pub(crate) fn set_limit(&mut self, bytes: u64) {
        self.limit = bytes;
        self.trim();
    }

    pub(crate) fn clear(&mut self, now: u64) {
        self.incidents.clear();
        self.steps.clear();
        self.cleared_at = now;
        self.rewrite_log();
    }

    pub(crate) fn used(&self) -> u64 {
        self.incidents.iter().map(bytes).sum::<u64>() + self.log_bytes as u64
    }

    /// Where the incidents go, and what the file says now.
    pub(crate) fn file(&self) -> (PathBuf, String) {
        let file = File {
            version: 1,
            limit: self.limit,
            cleared_at: self.cleared_at,
            incidents: self.incidents.iter().collect(),
        };
        let text = serde_json::to_string(&file).unwrap_or_default();
        (self.dir.join("incidents.json"), text)
    }
}

fn line(s: &Step) -> String {
    format!("{}\t{}\t{}\n", s.at, s.component, s.text)
}

fn parse(line: &str) -> Option<Step> {
    let mut parts = line.splitn(3, '\t');
    Some(Step {
        at: parts.next()?.parse().ok()?,
        component: parts.next()?.into(),
        text: parts.next()?.into(),
    })
}

/// Replaces a file in one go, so that a stop halfway leaves the old one.
pub(crate) fn replace(path: &Path, text: &str) {
    let part = path.with_extension("new");
    if std::fs::write(&part, text).is_ok() {
        let _ = std::fs::rename(&part, path);
    }
}
