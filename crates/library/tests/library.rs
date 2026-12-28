#![allow(clippy::unwrap_used)]
use music_core::*;
use music_library::*;

fn track(n: &str) -> Track {
    track_by(n, None)
}

fn track_by(n: &str, artist: Option<&str>) -> Track {
    Track {
        id: format!("yt:{n}").parse().unwrap(),
        title: n.into(),
        artists: artist
            .map(|a| ArtistRef {
                id: Some(format!("yt:{a}").parse().unwrap()),
                name: a.into(),
            })
            .into_iter()
            .collect(),
        album: None,
        duration_ms: Some(180_000),
        track_number: None,
        disc_number: None,
        year: None,
        isrc: None,
        artwork: vec![],
        bpm: None,
        loudness_db: None,
        explicit: false,
    }
}

fn id(n: &str) -> TrackId {
    format!("yt:{n}").parse().unwrap()
}

fn lib() -> Library {
    Library::open_in_memory("Phone-1").unwrap()
}

fn ready() -> DownloadUpdate {
    DownloadUpdate {
        state: DownloadState::Ready,
        path: Some("a.webm".into()),
        bytes: 1000,
        format: Some("opus-160".into()),
        failure: None,
        verified: true,
    }
}

#[test]
fn migrates_once_and_survives_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("profile/library.db");
    {
        let l = Library::open(&path, "mac").unwrap();
        assert_eq!(l.schema_version().unwrap(), SCHEMA_VERSION);
        l.like(&track("a")).unwrap();
    }
    let l = Library::open(&path, "mac").unwrap();
    assert_eq!(l.schema_version().unwrap(), SCHEMA_VERSION);
    assert!(l.is_liked(&id("a")).unwrap(), "data kept across reopen");
    assert_eq!(l.track(&id("a")).unwrap().unwrap().title, "a");
}

#[test]
fn refuses_a_library_from_a_newer_app() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("library.db");
    drop(Library::open(&path, "mac").unwrap());
    set_user_version(&path, SCHEMA_VERSION + 1);
    let err = Library::open(&path, "mac").err().unwrap();
    assert!(matches!(err, Error::Invalid { .. }), "{err:?}");
}

/// Pretends a newer app wrote the file. The database is closed (and its WAL
/// checkpointed), so the header in the main file is current.
fn set_user_version(path: &std::path::Path, v: u32) {
    // SQLite stores user_version as a big-endian u32 at byte offset 60 of the header.
    let mut bytes = std::fs::read(path).unwrap();
    bytes[60..64].copy_from_slice(&v.to_be_bytes());
    std::fs::write(path, bytes).unwrap();
}

#[test]
fn likes_newest_first() {
    let l = lib();
    l.like(&track("a")).unwrap();
    l.like(&track("b")).unwrap();
    l.like(&track("a")).unwrap(); // no duplicate
    assert_eq!(l.liked().unwrap(), [id("b"), id("a")]);
    l.unlike(&id("b")).unwrap();
    assert_eq!(l.liked().unwrap(), [id("a")]);
}

#[test]
fn blocks_filter_suggestions() {
    let l = lib();
    let b1 = l
        .block(BlockTarget::Artist("yt:loud".parse().unwrap()))
        .unwrap();
    assert_eq!(
        l.block(BlockTarget::Artist("yt:loud".parse().unwrap()))
            .unwrap(),
        b1,
        "blocking twice returns the same block"
    );
    l.block(BlockTarget::Track(id("x"))).unwrap();
    let f = l.block_filter().unwrap();
    assert!(f.blocks(&track_by("song", Some("loud"))));
    assert!(f.blocks(&track("x")));
    assert!(!f.blocks(&track_by("song", Some("quiet"))));
    l.unblock(b1).unwrap();
    assert!(
        !l.block_filter()
            .unwrap()
            .blocks(&track_by("s", Some("loud")))
    );
    assert!(matches!(l.unblock(b1), Err(Error::NotFound { .. })));
    assert_eq!(l.blocks().unwrap().len(), 1);
}

#[test]
fn playlists_edit_with_revisions() {
    let l = lib();
    let p = l.create_playlist("  Road trip ").unwrap();
    assert_eq!(p.source().as_str(), LIBRARY_SOURCE);
    assert!(p.local().starts_with("phone-1-"), "{p}");
    assert!(matches!(
        l.create_playlist("   "),
        Err(Error::Invalid { .. })
    ));

    let (e, rev) = l
        .add_to_playlist(&p, &[track("a"), track("b"), track("a")], 0)
        .unwrap();
    assert_eq!((e.len(), rev), (3, 1));
    // A stale revision is refused, not merged.
    assert!(matches!(
        l.add_to_playlist(&p, &[track("c")], 0),
        Err(Error::StaleRevision { current: 1 })
    ));
    let rev = l.move_playlist_entry(&p, e[2], 0, rev).unwrap();
    let rev = l.remove_from_playlist(&p, &[e[0]], rev).unwrap();
    let pl = l.playlist(&p).unwrap();
    assert_eq!(pl.summary.revision, rev);
    assert_eq!(pl.summary.title, "Road trip");
    let order: Vec<_> = pl.entries.iter().map(|(e, t, _)| (*e, t.clone())).collect();
    assert_eq!(
        order,
        [(e[2], id("a")), (e[1], id("b"))],
        "one copy removed"
    );
    assert!(pl.entries.iter().all(|(_, _, t)| t.is_some()));

    l.rename_playlist(&p, "Trip").unwrap();
    l.set_playlist_description(&p, "summer").unwrap();
    let copy = l.duplicate_playlist(&p).unwrap();
    let c = l.playlist(&copy).unwrap();
    assert_eq!(
        (
            c.summary.title.as_str(),
            c.summary.description.as_str(),
            c.entries.len()
        ),
        ("Trip (copy)", "summer", 2)
    );
    assert_ne!(
        c.entries[0].0, pl.entries[0].0,
        "copies get their own entry IDs"
    );
    assert_eq!(l.playlists().unwrap().len(), 2);
}

#[test]
fn delete_hides_and_undo_restores() {
    let l = lib();
    let p = l.create_playlist("Gym").unwrap();
    l.add_to_playlist(&p, &[track("a")], 0).unwrap();
    l.save_playlist(&p).unwrap();
    l.delete_playlist(&p).unwrap();
    assert!(l.playlists().unwrap().is_empty());
    assert!(matches!(l.playlist(&p), Err(Error::NotFound { .. })));
    assert!(l.pins(&id("a")).unwrap().is_empty(), "pins go with it");
    l.undo_delete_playlist(&p).unwrap();
    assert_eq!(l.playlist(&p).unwrap().entries.len(), 1);
    assert_eq!(l.pins(&id("a")).unwrap(), [PinReason::Playlist(p.clone())]);
    assert_eq!(l.purge_deleted_playlists(0).unwrap(), 0);
    l.delete_playlist(&p).unwrap();
    assert_eq!(l.purge_deleted_playlists(-1).unwrap(), 1);
    assert!(matches!(
        l.undo_delete_playlist(&p),
        Err(Error::NotFound { .. })
    ));
}

#[test]
fn saved_playlists_pin_and_unsave_keeps_other_reasons() {
    let l = lib();
    let p = l.create_playlist("Offline").unwrap();
    let (e, rev) = l.add_to_playlist(&p, &[track("a"), track("b")], 0).unwrap();
    assert!(l.pin(&track("a"), &PinReason::Manual).unwrap(), "first pin");
    assert!(!l.pin(&track("a"), &PinReason::Manual).unwrap());

    // Only b needs a new download: a was already pinned.
    assert_eq!(l.save_playlist(&p).unwrap(), [id("b")]);
    assert!(l.playlist(&p).unwrap().summary.saved);

    // Tracks added later are pinned too.
    let (_, rev) = l.add_to_playlist(&p, &[track("c")], rev).unwrap();
    assert_eq!(l.pins(&id("c")).unwrap(), [PinReason::Playlist(p.clone())]);

    // Removing b from the playlist drops its pin.
    l.remove_from_playlist(&p, &[e[1]], rev).unwrap();
    assert!(l.pins(&id("b")).unwrap().is_empty());

    // Unsave: a keeps its manual pin, c is left with none.
    assert_eq!(l.unsave_playlist(&p).unwrap(), [id("c")]);
    assert_eq!(l.pins(&id("a")).unwrap(), [PinReason::Manual]);
    assert!(
        l.unpin(&id("a"), &PinReason::Manual).unwrap(),
        "last pin gone"
    );
}

#[test]
fn downloads_tiles_and_cleanup() {
    let l = lib();
    let p = l.create_playlist("Tile").unwrap();
    l.add_to_playlist(&p, &[track("a"), track("b")], 0).unwrap();
    l.save_playlist(&p).unwrap();
    assert_eq!(l.missing_downloads().unwrap(), [id("a"), id("b")]);

    l.update_download(&id("a"), &ready()).unwrap();
    l.update_download(
        &id("b"),
        &DownloadUpdate {
            state: DownloadState::Failed,
            failure: Some("blocked_by_provider".into()),
            verified: false,
            path: None,
            bytes: 0,
            format: None,
        },
    )
    .unwrap();
    assert_eq!(l.playlist_readiness(&p).unwrap(), (1, 2));
    assert_eq!(l.offline_library().unwrap(), [id("a")]);
    assert_eq!(l.missing_downloads().unwrap(), [id("b")]);
    let d = l.download(&id("a")).unwrap().unwrap();
    assert_eq!(d.state, DownloadState::Ready);
    assert!(d.verified_at.is_some());
    assert_eq!(d.pins, [PinReason::Playlist(p.clone())]);
    assert_eq!(l.downloads_bytes().unwrap(), 1000);

    // Unsaving leaves the files unpinned, so they can be cleaned up.
    l.unsave_playlist(&p).unwrap();
    assert_eq!(l.unpinned_downloads().unwrap().len(), 2);
    l.remove_download(&id("a")).unwrap();
    assert!(l.download(&id("a")).unwrap().is_none());
}

#[test]
fn extras_are_recorded_per_kind() {
    let l = lib();
    let t = id("a");
    l.set_extra(&t, ExtraKind::Lyrics, &ExtraState::Ready { bytes: 12 })
        .unwrap();
    l.set_extra(
        &t,
        ExtraKind::Artwork,
        &ExtraState::Missing {
            reason: "network".into(),
        },
    )
    .unwrap();
    l.set_extra(&t, ExtraKind::Analysis, &ExtraState::Off)
        .unwrap();
    l.set_extra(&t, ExtraKind::Artwork, &ExtraState::Ready { bytes: 5 })
        .unwrap();
    let mut got = l.extras(&t).unwrap();
    got.sort_by_key(|(k, _)| format!("{k:?}"));
    assert_eq!(
        got,
        [
            (ExtraKind::Analysis, ExtraState::Off),
            (ExtraKind::Artwork, ExtraState::Ready { bytes: 5 }),
            (ExtraKind::Lyrics, ExtraState::Ready { bytes: 12 }),
        ]
    );
}

#[test]
fn history_pages_newest_first() {
    let l = lib();
    for i in 0..5 {
        l.record_listen(&ListenEvent {
            track: id(if i % 2 == 0 { "a" } else { "b" }),
            played_at: 1000 + i,
            played_ms: 30_000,
            manual: i == 0,
            device: "mac".into(),
        })
        .unwrap();
    }
    let first = l.history(None, 2).unwrap();
    assert_eq!(
        first.iter().map(|h| h.event.played_at).collect::<Vec<_>>(),
        [1004, 1003]
    );
    let next = l.history(Some(first[1].id), 10).unwrap();
    assert_eq!(next.len(), 3);
    assert!(next.last().unwrap().event.manual);
    assert_eq!(l.play_count(&id("a")).unwrap(), 3);
}

#[test]
fn settings_round_trip() {
    let l = lib();
    assert_eq!(l.setting::<u32>("mix.familiar").unwrap(), None);
    l.set_setting("mix.familiar", &69u32).unwrap();
    l.set_setting("mix.familiar", &70u32).unwrap();
    assert_eq!(l.setting::<u32>("mix.familiar").unwrap(), Some(70));
}

#[test]
fn background_info_remembers_hits_and_misses() {
    let l = lib();
    assert_eq!(l.enrichment::<String>("lyrics", "ytmusic:a").unwrap(), None);
    l.set_enrichment("lyrics", "ytmusic:a", Some(&"words".to_string()))
        .unwrap();
    let (v, at) = l
        .enrichment::<String>("lyrics", "ytmusic:a")
        .unwrap()
        .unwrap();
    assert_eq!(v.as_deref(), Some("words"));
    assert!(at > 0);
    // A miss replaces the hit, and is remembered as a miss.
    l.set_enrichment::<String>("lyrics", "ytmusic:a", None)
        .unwrap();
    let (v, _) = l
        .enrichment::<String>("lyrics", "ytmusic:a")
        .unwrap()
        .unwrap();
    assert_eq!(v, None);
    // Kinds are separate.
    assert_eq!(
        l.enrichment::<String>("credits", "ytmusic:a").unwrap(),
        None
    );
}

#[test]
fn a_library_from_before_dislikes_is_upgraded_in_place() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("library.db");
    Library::open(&path, "mac")
        .unwrap()
        .like(&track("a"))
        .unwrap();
    {
        let c = rusqlite::Connection::open(&path).unwrap();
        c.execute_batch(
            "DROP TABLE dislikes; DROP TABLE followed_playlists; PRAGMA user_version = 2;",
        )
        .unwrap();
    }
    let l = Library::open(&path, "mac").unwrap();
    assert_eq!(l.schema_version().unwrap(), SCHEMA_VERSION);
    assert_eq!(l.liked().unwrap(), [id("a")]);
    assert!(l.disliked().unwrap().is_empty());
    assert!(l.followed_playlists().unwrap().is_empty());
}

#[test]
fn a_song_is_liked_or_disliked_never_both() {
    let l = lib();
    l.like(&track("a")).unwrap();
    l.dislike(&track("a")).unwrap();
    l.dislike(&track("a")).unwrap();
    assert!(!l.is_liked(&id("a")).unwrap());
    assert_eq!(l.disliked().unwrap(), [id("a")]);
    let hidden = |t: &str| l.block_and_dislike_filter().unwrap().blocks(&track(t));
    assert!(hidden("a"));
    assert!(!l.block_filter().unwrap().blocks(&track("a")));
    l.like(&track("a")).unwrap();
    assert!(l.disliked().unwrap().is_empty());
    l.dislike(&track("b")).unwrap();
    l.undislike(&id("b")).unwrap();
    assert!(!hidden("b"));
}

#[test]
fn a_kept_playlist_holds_its_songs_in_order_with_repeats() {
    let l = lib();
    let mut p = Playlist {
        id: "yt:PL1".parse().unwrap(),
        title: "Hits".into(),
        owner: Some("Someone".into()),
        description: None,
        track_count: None,
        artwork: vec![],
        revision: None,
    };
    l.follow_playlist(&p, &[track("b"), track("a"), track("b")])
        .unwrap();
    p.title = "Hits 2".into();
    l.follow_playlist(&p, &[track("b"), track("a"), track("b")])
        .unwrap();
    assert_eq!(l.followed_playlists().unwrap().len(), 1, "updated in place");
    let kept = l.followed_playlist(&p.id).unwrap().unwrap();
    assert_eq!(kept.playlist.title, "Hits 2");
    let ids: Vec<_> = kept.tracks.into_iter().map(|t| t.id).collect();
    assert_eq!(ids, [id("b"), id("a"), id("b")]);
    l.unfollow_playlist(&p.id).unwrap();
    assert!(l.followed_playlist(&p.id).unwrap().is_none());
}
