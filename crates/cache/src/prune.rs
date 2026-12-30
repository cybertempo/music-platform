//! Keeps the stream cache under a size limit by removing the least recently used
//! assets (audit M9). Saved songs live outside the cache, so they are never touched.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::time::SystemTime;

use crate::open_files;

/// What [`prune`] did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PruneReport {
    /// Bytes the cache holds after pruning.
    pub kept_bytes: u64,
    /// Bytes removed.
    pub removed_bytes: u64,
    /// Assets removed.
    pub removed_assets: usize,
}

#[derive(Default)]
struct Group {
    bytes: u64,
    newest: Option<SystemTime>,
    files: Vec<std::path::PathBuf>,
}

/// Removes whole assets (every file named `<id>.*`) from `dir`, oldest use first,
/// until the total is at most `limit_bytes`. Assets in `keep`, and those open when their
/// turn comes, are never removed, even if that leaves the cache over the limit.
pub fn prune(dir: &Path, limit_bytes: u64, keep: &HashSet<String>) -> std::io::Result<PruneReport> {
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(PruneReport::default()),
        Err(e) => return Err(e),
    };
    let mut groups: HashMap<String, Group> = HashMap::new();
    for entry in entries {
        let entry = entry?;
        let meta = match entry.metadata() {
            Ok(m) if m.is_file() => m,
            _ => continue,
        };
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some((id, _)) = name.split_once('.') else {
            continue;
        };
        let g = groups.entry(id.to_owned()).or_default();
        g.bytes += meta.len();
        let used = meta.modified().ok();
        g.newest = g.newest.max(used);
        g.files.push(entry.path());
    }
    let mut total: u64 = groups.values().map(|g| g.bytes).sum();
    let mut report = PruneReport::default();
    if total > limit_bytes {
        let mut order: Vec<(String, Group)> = groups
            .into_iter()
            .filter(|(id, _)| !keep.contains(id))
            .collect();
        order.sort_by_key(|(_, g)| g.newest);
        for (id, g) in order {
            if total <= limit_bytes {
                break;
            }
            let removed = open_files::unless_open(dir, &id, || {
                for f in &g.files {
                    match std::fs::remove_file(f) {
                        Ok(()) => {}
                        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                        Err(e) => return Err(e),
                    }
                }
                Ok(())
            });
            let Some(removed) = removed else {
                continue;
            };
            removed?;
            total -= g.bytes;
            report.removed_bytes += g.bytes;
            report.removed_assets += 1;
        }
    }
    report.kept_bytes = total;
    Ok(report)
}

/// Removes asset `id`. False if it is open; [`crate::Asset::start_over`] is for that.
pub fn discard(dir: &Path, id: &str) -> std::io::Result<bool> {
    let prefix = format!("{id}.");
    let removed = open_files::unless_open(dir, id, || {
        for entry in std::fs::read_dir(dir)?.flatten() {
            if entry.file_name().to_string_lossy().starts_with(&prefix) {
                std::fs::remove_file(entry.path())?;
            }
        }
        Ok(())
    });
    removed.transpose().map(|r| r.is_some())
}

/// Marks every file of asset `id` as just used, so [`prune`] keeps it longest.
/// Reading a file doesn't change its modified time, so the engine calls this
/// whenever it opens an asset.
pub fn touch(dir: &Path, id: &str) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let prefix = format!("{id}.");
    let now = SystemTime::now();
    for entry in entries.flatten() {
        if entry.file_name().to_string_lossy().starts_with(&prefix)
            && let Ok(f) = std::fs::File::options().write(true).open(entry.path())
        {
            let _ = f.set_modified(now);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn put(dir: &Path, name: &str, len: usize, age_s: u64) {
        let p = dir.join(name);
        std::fs::write(&p, vec![0u8; len]).unwrap();
        let t = SystemTime::now() - Duration::from_secs(age_s);
        std::fs::File::options()
            .write(true)
            .open(&p)
            .unwrap()
            .set_modified(t)
            .unwrap();
    }

    #[test]
    fn removes_the_oldest_whole_assets_until_under_the_limit() {
        let d = tempfile::tempdir().unwrap();
        put(d.path(), "old.webm", 100, 300);
        put(d.path(), "old.sha256", 10, 300);
        put(d.path(), "mid.part", 100, 200);
        put(d.path(), "mid.progress.json", 10, 200);
        put(d.path(), "new.webm", 100, 10);
        let r = prune(d.path(), 220, &HashSet::new()).unwrap();
        assert_eq!(r.removed_assets, 1);
        assert_eq!(r.removed_bytes, 110);
        assert_eq!(r.kept_bytes, 210);
        assert!(!d.path().join("old.webm").exists());
        assert!(!d.path().join("old.sha256").exists(), "no orphan sidecar");
        assert!(d.path().join("mid.part").exists());
        assert!(d.path().join("new.webm").exists());
    }

    #[test]
    fn a_touched_asset_counts_as_recently_used() {
        let d = tempfile::tempdir().unwrap();
        put(d.path(), "replayed.webm", 100, 900);
        put(d.path(), "recent.webm", 100, 100);
        touch(d.path(), "replayed");
        prune(d.path(), 150, &HashSet::new()).unwrap();
        assert!(d.path().join("replayed.webm").exists());
        assert!(!d.path().join("recent.webm").exists());
    }

    #[test]
    fn never_removes_an_asset_in_use() {
        let d = tempfile::tempdir().unwrap();
        put(d.path(), "playing.part", 500, 900);
        put(d.path(), "other.webm", 100, 10);
        let keep: HashSet<String> = ["playing".to_owned()].into();
        let r = prune(d.path(), 0, &keep).unwrap();
        assert!(d.path().join("playing.part").exists());
        assert!(!d.path().join("other.webm").exists());
        assert_eq!(r.kept_bytes, 500);
    }

    #[test]
    fn under_the_limit_or_missing_dir_does_nothing() {
        let d = tempfile::tempdir().unwrap();
        put(d.path(), "a.webm", 100, 10);
        assert_eq!(
            prune(d.path(), 1_000, &HashSet::new())
                .unwrap()
                .removed_assets,
            0
        );
        assert!(d.path().join("a.webm").exists());
        let gone = d.path().join("nope");
        assert_eq!(
            prune(&gone, 0, &HashSet::new()).unwrap(),
            PruneReport::default()
        );
    }
}
