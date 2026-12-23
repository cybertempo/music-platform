//! A library that can't be opened is reported, not silently replaced (audit M12).
#![allow(clippy::unwrap_used)]

use music_core::*;
use music_engine::{Engine, Registry};

fn env(dir: &std::path::Path) -> HostEnv {
    HostEnv {
        os: Os::Linux,
        device_id: DeviceId("test".into()),
        device_name: "test".into(),
        data_dir: dir.join("data"),
        cache_dir: dir.join("cache"),
        music_root: dir.join("music"),
        library_dirs: vec![],
    }
}

#[tokio::test]
async fn a_healthy_library_reports_no_problem() {
    let dir = tempfile::tempdir().unwrap();
    let (engine, _cmds) = Engine::new(env(dir.path()), Registry::new());
    assert_eq!(engine.library_problem(), None);
}

#[tokio::test]
async fn an_unreadable_library_is_reported_and_left_alone() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    std::fs::create_dir_all(&data).unwrap();
    let garbage = b"this is not a database, but it is the listener's file".to_vec();
    std::fs::write(data.join("library.db"), &garbage).unwrap();

    let (engine, _cmds) = Engine::new(env(dir.path()), Registry::new());
    assert!(engine.library_problem().is_some(), "the app can ask why");
    drop(engine);
    assert_eq!(
        std::fs::read(data.join("library.db")).unwrap(),
        garbage,
        "the file is not overwritten"
    );
}
