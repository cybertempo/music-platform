//! Finds songs the cache already holds in full, so they can play without the network.

use std::path::{Path, PathBuf};

use crate::asset::Meta;

const PROGRESS: &str = ".progress.json";

/// The largest complete copy among the assets whose ID starts with `id_prefix` (one song
/// in any format), marked as just used so [`crate::prune`] keeps it longest. Reads the
/// folder, so call it off the async threads.
pub fn complete_copy(dir: &Path, id_prefix: &str) -> Option<PathBuf> {
    let mut best: Option<(u64, String, PathBuf)> = None;
    for entry in std::fs::read_dir(dir).ok()?.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(id) = name.strip_suffix(PROGRESS) else {
            continue;
        };
        if !id.starts_with(id_prefix) {
            continue;
        }
        let Some(meta) = std::fs::read(entry.path())
            .ok()
            .and_then(|raw| serde_json::from_slice::<Meta>(&raw).ok())
        else {
            continue;
        };
        let len = meta.identity.content_length;
        if meta.done.is_empty() || !meta.done.iter().all(|d| *d) {
            continue;
        }
        if best.as_ref().is_some_and(|(b, ..)| *b >= len) {
            continue;
        }
        if let Some(path) = data_file(dir, id, len) {
            best = Some((len, id.to_owned(), path));
        }
    }
    let (_, id, path) = best?;
    crate::touch(dir, &id);
    Some(path)
}

/// The asset's audio: the published file, or the part file streaming filled up.
fn data_file(dir: &Path, id: &str, len: u64) -> Option<PathBuf> {
    std::fs::read_dir(dir).ok()?.flatten().find_map(|e| {
        let name = e.file_name().to_string_lossy().into_owned();
        let ext = name.strip_prefix(id)?.strip_prefix('.')?;
        let audio = !matches!(ext, "progress.json" | "sha256");
        let whole = e.metadata().is_ok_and(|m| m.is_file() && m.len() == len);
        (audio && whole).then(|| e.path())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(dir: &Path, id: &str, ext: &str, len: usize, done: &[bool]) {
        std::fs::write(dir.join(format!("{id}.{ext}")), vec![1u8; len]).unwrap();
        let meta = serde_json::json!({
            "identity": { "source_key": id, "content_length": len },
            "chunk_bytes": 4, "done": done,
            "first_chunk_sha256": null, "sha256": null, "published": ext != "part",
        });
        std::fs::write(dir.join(format!("{id}{PROGRESS}")), meta.to_string()).unwrap();
    }

    #[test]
    fn picks_the_best_whole_copy_of_the_song() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        assert_eq!(complete_copy(d, "a7c"), None);
        put(d, "a7c01", "part", 8, &[true, true]);
        put(d, "a7c02", "webm", 12, &[true, true, true]);
        put(d, "a7c03", "part", 40, &[true, false]);
        put(d, "b7c01", "webm", 90, &[true]);
        assert_eq!(complete_copy(d, "a7c"), Some(d.join("a7c02.webm")));
        std::fs::remove_file(d.join("a7c02.webm")).unwrap();
        assert_eq!(complete_copy(d, "a7c"), Some(d.join("a7c01.part")));
        // Cut short by something else: not whole any more.
        std::fs::write(d.join("a7c01.part"), [1u8; 3]).unwrap();
        assert_eq!(complete_copy(d, "a7c"), None);
    }
}
