//! Finds songs the cache already holds in full, so they can play without the network.

use std::path::{Path, PathBuf};

use crate::asset::Meta;

const PROGRESS: &str = ".progress.json";

/// The largest complete copy among the assets whose ID starts with `id_prefix` (one song
/// in any format), marked as just used so [`crate::prune`] keeps it longest. With
/// `chosen_for`, only copies that were chosen for that wish count (see
/// [`crate::AssetConfig::chosen_for`]). Reads the folder, so call it off the async threads.
pub fn complete_copy(dir: &Path, id_prefix: &str, chosen_for: Option<&str>) -> Option<PathBuf> {
    let mut whole: Vec<(u64, String, PathBuf, Meta)> = Vec::new();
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
        if chosen_for.is_some_and(|w| !meta.chosen_for.iter().any(|c| c == w)) {
            continue;
        }
        if let Some(path) = data_file(dir, id, len) {
            whole.push((len, id.to_owned(), path, meta));
        }
    }
    whole.sort_by_key(|(len, ..)| std::cmp::Reverse(*len));
    // It plays without going through the asset, which would notice damage and repair it.
    let (_, id, path, _) = whole
        .into_iter()
        .find(|(_, _, path, meta)| meta.vouches_for(path).unwrap_or(false))?;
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

    /// SHA-256 of the bytes 1, 1, 1, 1.
    const FOUR_ONES: &str = "27ecd0a598e76f8a2fd264d427df0a119903e8eae384e478902541756f089dd1";

    fn put(dir: &Path, id: &str, ext: &str, len: usize, done: &[bool]) {
        std::fs::write(dir.join(format!("{id}.{ext}")), vec![1u8; len]).unwrap();
        let meta = serde_json::json!({
            "identity": { "source_key": id, "content_length": len },
            "chunk_bytes": 4, "done": done, "chunk_sha256": vec![FOUR_ONES; done.len()],
            "first_chunk_sha256": null, "sha256": null, "published": ext != "part",
        });
        std::fs::write(dir.join(format!("{id}{PROGRESS}")), meta.to_string()).unwrap();
    }

    #[test]
    fn picks_the_best_whole_copy_of_the_song() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        assert_eq!(complete_copy(d, "a7c", None), None);
        put(d, "a7c01", "part", 8, &[true, true]);
        put(d, "a7c02", "webm", 12, &[true, true, true]);
        put(d, "a7c03", "part", 40, &[true, false]);
        put(d, "b7c01", "webm", 90, &[true]);
        assert_eq!(complete_copy(d, "a7c", None), Some(d.join("a7c02.webm")));
        // Damaged, at the same length.
        std::fs::write(d.join("a7c02.webm"), [1, 1, 1, 1, 1, 2, 1, 1, 1, 1, 1, 1]).unwrap();
        assert_eq!(complete_copy(d, "a7c", None), Some(d.join("a7c01.part")));
        // Cut short by something else: not whole any more.
        std::fs::write(d.join("a7c01.part"), [1u8; 3]).unwrap();
        assert_eq!(complete_copy(d, "a7c", None), None);
    }
}
