#[cfg(not(windows))]
use std::io::ErrorKind;
use std::io::Result;
use std::path::Path;

/// Moves `from` to `to` in one step, and never replaces a file that is at `to`.
///
/// [`ErrorKind::AlreadyExists`]: something is there. [`ErrorKind::Unsupported`]: this
/// system or this disk can't promise it; nothing was moved.
///
/// * Linux: `renameat2(RENAME_NOREPLACE)`. The usual disks have it; some network and
///   FUSE ones don't.
/// * Android: the same call. Shared storage passes it on in recent versions of the
///   system's media module and refuses it (`EINVAL`) in older ones.
/// * macOS: `renameatx_np(RENAME_EXCL)`. APFS and HFS+ have it; exFAT and network disks
///   may not.
/// * Windows: `MoveFileEx` without its replace flag, which every disk has.
#[cfg(unix)]
pub fn rename_new(from: &Path, to: &Path) -> Result<()> {
    #[cfg(any(target_vendor = "apple", target_os = "linux", target_os = "android"))]
    {
        use rustix::fs::{CWD, RenameFlags, renameat_with};
        use rustix::io::Errno;
        renameat_with(CWD, from, CWD, to, RenameFlags::NOREPLACE).map_err(|e| match e {
            Errno::INVAL | Errno::NOSYS | Errno::NOTSUP => ErrorKind::Unsupported.into(),
            e => e.into(),
        })
    }
    #[cfg(not(any(target_vendor = "apple", target_os = "linux", target_os = "android")))]
    {
        let _ = (from, to);
        Err(ErrorKind::Unsupported.into())
    }
}

#[cfg(windows)]
pub fn rename_new(from: &Path, to: &Path) -> Result<()> {
    let mut held = tempfile::TempPath::try_from_path(from)?;
    // `from` is a real file: it must never be deleted here, whatever happens.
    held.disable_cleanup(true);
    held.persist_noclobber(to).map_err(|e| e.error)
}

#[cfg(not(any(unix, windows)))]
pub fn rename_new(_: &Path, _: &Path) -> Result<()> {
    Err(ErrorKind::Unsupported.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(windows)]
    use std::io::ErrorKind;

    #[test]
    fn it_moves_but_never_replaces() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = (dir.path().join("a"), dir.path().join("b"));
        std::fs::write(&a, b"a").unwrap();
        rename_new(&a, &b).unwrap();
        assert!(!a.exists());
        std::fs::write(&a, b"other").unwrap();
        // Also not an empty one.
        for there in [&b"a"[..], b""] {
            std::fs::write(&b, there).unwrap();
            let e = rename_new(&a, &b).unwrap_err();
            assert_eq!(e.kind(), ErrorKind::AlreadyExists);
            assert_eq!(std::fs::read(&a).unwrap(), b"other");
            assert_eq!(std::fs::read(&b).unwrap(), there);
        }
        std::fs::remove_file(&a).unwrap();
        let gone = rename_new(&a, &dir.path().join("c")).unwrap_err();
        assert_eq!(gone.kind(), ErrorKind::NotFound);
    }
}
