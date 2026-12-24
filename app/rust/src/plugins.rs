//! Which plugins this build registers, and where their files live. Not part of the
//! Dart API: nothing here is visible to flutter_rust_bridge.

use std::sync::Arc;

use music_core::{Feature, HostEnv, Result};
use music_engine::Registry;
use source_local::LocalSource;

/// Builds the plugin registry. A plugin that fails to register is left out with an
/// error in the log, so the app still starts. Returns the local source too, so the
/// caller can start its first scan once the engine is running.
pub(crate) fn registry(env: &HostEnv, base: Registry) -> (Registry, Option<Arc<LocalSource>>) {
    let mut reg = base;
    let local = reg
        .has(Feature::LocalFiles)
        .then(|| local_source(env))
        .flatten();
    if let Some(local) = &local {
        reg = add(reg, "local source", |r| r.with_source(local.clone()));
        reg = add(reg, "local files", |r| {
            r.with_resolver(Arc::new(local.resolver()))
        });
    }
    #[cfg(not(target_os = "android"))]
    if reg.has(Feature::YtDlp)
        && let Some(ytdlp) = ytdlp::resolver(env)
    {
        reg = add(reg, "yt-dlp", |r| r.with_resolver(Arc::new(ytdlp)));
    }
    (reg, local)
}

fn add(reg: Registry, what: &str, f: impl FnOnce(Registry) -> Result<Registry>) -> Registry {
    match f(reg.clone()) {
        Ok(r) => r,
        Err(e) => {
            // Only a duplicate ID fails, which is a programming error.
            tracing::error!(plugin = what, error = %e, "plugin registration failed");
            reg
        }
    }
}

/// The local source starts with no folders: [`crate::folders::Folders`] sets them from
/// the saved list. The app's own downloads folder is always skipped, since the library
/// already lists those songs as saved.
fn local_source(env: &HostEnv) -> Option<Arc<LocalSource>> {
    match LocalSource::new(Vec::new(), env.cache_dir.join("art")) {
        Ok(s) => Some(Arc::new(s.excluding(vec![env.music_root.clone()]))),
        Err(e) => {
            tracing::error!(error = %e, "local source unavailable");
            None
        }
    }
}

#[cfg(not(target_os = "android"))]
pub(crate) mod ytdlp {
    use std::path::{Path, PathBuf};

    use music_core::HostEnv;
    use resolver_ytdlp::{Config, WORKER_PY, YtDlpResolver};

    /// Development override: a Python that has yt-dlp installed.
    pub(crate) const PYTHON_ENV: &str = "MUSIC_YTDLP_PYTHON";
    /// Development override: the folder holding the `deno` binary.
    pub(crate) const DENO_ENV: &str = "MUSIC_YTDLP_DENO_DIR";

    /// The helper's files. Until the installer bundles it (see the plan's helper
    /// section), it lives under `<data dir>/helpers/`:
    ///
    /// ```text
    /// helpers/ytdlp/        Python environment with yt-dlp (bin/python3, or python.exe on Windows)
    /// helpers/deno/         deno binary, for YouTube's player challenges
    /// helpers/ytdlp_worker.py   written by the app on every start
    /// ```
    pub(crate) struct Paths {
        pub python: PathBuf,
        pub deno_dir: PathBuf,
        pub worker: PathBuf,
    }

    pub(crate) fn paths(data_dir: &Path, env_var: impl Fn(&str) -> Option<String>) -> Paths {
        let helpers = data_dir.join("helpers");
        let python = env_var(PYTHON_ENV).map_or_else(
            || {
                if cfg!(windows) {
                    helpers.join("ytdlp").join("python.exe")
                } else {
                    helpers.join("ytdlp").join("bin").join("python3")
                }
            },
            PathBuf::from,
        );
        let deno_dir = env_var(DENO_ENV).map_or_else(|| helpers.join("deno"), PathBuf::from);
        Paths {
            python,
            deno_dir,
            worker: helpers.join("ytdlp_worker.py"),
        }
    }

    /// The yt-dlp resolver, or `None` if the helper isn't installed. Without it the
    /// engine still plays saved, local and (on later builds) Navidrome music.
    pub(crate) fn resolver(env: &HostEnv) -> Option<YtDlpResolver> {
        let p = paths(&env.data_dir, |k| std::env::var(k).ok());
        if !p.python.is_file() {
            tracing::info!("yt-dlp helper not installed; YouTube playback off on this device");
            return None;
        }
        if let Err(e) = write_worker(&p.worker) {
            tracing::error!(error = %e, "could not write the yt-dlp worker");
            return None;
        }
        let mut cfg = Config::new(p.python, p.worker, env.cache_dir.join("yt-dlp"));
        cfg.extra_path = vec![p.deno_dir];
        Some(YtDlpResolver::new(cfg))
    }

    /// Writes the worker script that matches this build, only when it differs.
    pub(crate) fn write_worker(path: &Path) -> std::io::Result<()> {
        if std::fs::read_to_string(path).is_ok_and(|s| s == WORKER_PY) {
            return Ok(());
        }
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("py.tmp");
        std::fs::write(&tmp, WORKER_PY)?;
        std::fs::rename(&tmp, path)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use music_core::{DeviceId, Features, Os};
    use std::path::PathBuf;

    fn env(dir: &std::path::Path, library: Vec<PathBuf>) -> HostEnv {
        HostEnv {
            os: Os::MacOs,
            device_id: DeviceId("test".into()),
            device_name: "test".into(),
            data_dir: dir.join("data"),
            cache_dir: dir.join("cache"),
            music_root: dir.join("Music/Xendale"),
            library_dirs: library,
        }
    }

    #[tokio::test]
    async fn local_source_is_registered_and_skips_the_downloads_folder() {
        let dir = tempfile::tempdir().unwrap();
        let e = env(dir.path(), vec![]);
        let (reg, local) = registry(&e, Registry::new());
        let local = local.unwrap();
        assert!(reg.resolvers().iter().any(|r| r.id() == "local"));
        local.set_roots(vec![dir.path().join("Music")]);
        // An empty file is unreadable, which is enough to see what the scan visits.
        std::fs::create_dir_all(dir.path().join("Music/Xendale")).unwrap();
        std::fs::write(dir.path().join("Music/Xendale/saved.mp3"), b"").unwrap();
        std::fs::write(dir.path().join("Music/mine.mp3"), b"").unwrap();
        let report = local.rescan().await.unwrap();
        assert_eq!(report.unreadable, 1, "only Music/mine.mp3 is visited");
    }

    #[tokio::test]
    async fn local_files_off_registers_nothing_for_them() {
        let dir = tempfile::tempdir().unwrap();
        let base = Registry::new().with_features(Features::default().without(Feature::LocalFiles));
        let (reg, local) = registry(&env(dir.path(), vec![]), base);
        assert!(local.is_none());
        assert_eq!(reg.sources().count(), 0);
        assert!(reg.resolvers().iter().all(|r| r.id() != "local"));
    }

    #[cfg(not(target_os = "android"))]
    #[test]
    fn ytdlp_paths_and_overrides() {
        let data = std::path::Path::new("/data");
        let p = ytdlp::paths(data, |_| None);
        assert!(p.python.starts_with("/data/helpers/ytdlp"));
        assert_eq!(p.deno_dir, data.join("helpers/deno"));
        assert_eq!(p.worker, data.join("helpers/ytdlp_worker.py"));
        let p = ytdlp::paths(data, |k| match k {
            ytdlp::PYTHON_ENV => Some("/py".into()),
            ytdlp::DENO_ENV => Some("/deno".into()),
            _ => None,
        });
        assert_eq!(p.python, PathBuf::from("/py"));
        assert_eq!(p.deno_dir, PathBuf::from("/deno"));
    }

    #[cfg(not(target_os = "android"))]
    #[test]
    fn ytdlp_off_without_helper_and_worker_rewritten_when_stale() {
        let dir = tempfile::tempdir().unwrap();
        let e = env(dir.path(), vec![]);
        if std::env::var(ytdlp::PYTHON_ENV).is_err() {
            assert!(ytdlp::resolver(&e).is_none());
        }
        let w = dir.path().join("h/ytdlp_worker.py");
        ytdlp::write_worker(&w).unwrap();
        std::fs::write(&w, "old").unwrap();
        ytdlp::write_worker(&w).unwrap();
        assert_eq!(
            std::fs::read_to_string(&w).unwrap(),
            resolver_ytdlp::WORKER_PY
        );
    }
}
