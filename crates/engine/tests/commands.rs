//! Search across sources, play by ID, previous.
#![allow(clippy::unwrap_used)]
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use music_core::*;
use music_engine::{Engine, PlayerCommands, Registry};

struct Resolver;

#[async_trait]
impl StreamResolver for Resolver {
    fn id(&self) -> &str {
        "fake"
    }
    fn handles(&self, _: &TrackId) -> bool {
        true
    }
    async fn resolve(&self, t: &TrackId, _: &AudioPreference) -> Result<ResolvedStream> {
        Ok(ResolvedStream {
            url: format!("https://example.invalid/{}", t.local()),
            headers: vec![],
            codec: AudioCodec::Opus,
            container: Container::Webm,
            bitrate_kbps: Some(160),
            content_length: None,
            expires_at_unix_ms: None,
            fetch: FetchStrategy::Whole,
            loudness_db: None,
            resolved_by: "fake".into(),
        })
    }
}

/// `good` finds `<query>-1`, `<query>-2` and one album; `down` is rate limited;
/// `nosearch` can't search at all.
struct Source {
    id: SourceId,
    search: bool,
    fails: bool,
}

#[async_trait]
impl MusicSource for Source {
    fn id(&self) -> &SourceId {
        &self.id
    }
    fn display_name(&self) -> &str {
        self.id.as_str()
    }
    fn capabilities(&self) -> SourceCapabilities {
        SourceCapabilities {
            search: self.search,
            ..Default::default()
        }
    }
    async fn track(&self, id: &TrackId) -> Result<Track> {
        if id.local() == "missing" {
            return Err(Error::NotFound {
                what: "missing".into(),
            });
        }
        Ok(track(self.id.as_str(), id.local()))
    }
    async fn search(&self, q: &SearchQuery) -> Result<Page<SearchItem>> {
        if self.fails {
            return Err(Error::RateLimited {
                retry_after_ms: None,
            });
        }
        Ok(Page::last(vec![
            SearchItem::Track(track(self.id.as_str(), &format!("{}-1", q.text))),
            SearchItem::Track(track(self.id.as_str(), &format!("{}-2", q.text))),
            SearchItem::Album(Album {
                id: AlbumId::new(self.id.clone(), "al").unwrap(),
                title: "Album".into(),
                artists: vec![],
                year: None,
                artwork: vec![],
                track_count: None,
            }),
        ]))
    }
    /// `good` has one shelf, `down` is rate limited, `nosearch` has none.
    async fn home(&self) -> Result<Vec<Shelf>> {
        match self.id.as_str() {
            "good" => Ok(vec![Shelf {
                id: "good:top".into(),
                title: "Top songs".into(),
                items: vec![SearchItem::Track(track("good", "hit"))],
            }]),
            "down" => Err(Error::RateLimited {
                retry_after_ms: None,
            }),
            _ => Err(Error::unsupported("home")),
        }
    }
    /// Album "al" has 3 tracks over two pages.
    async fn album(&self, id: &AlbumId) -> Result<AlbumDetails> {
        Ok(AlbumDetails {
            album: album(id.clone()),
            tracks: Page {
                items: vec![
                    track(self.id.as_str(), "al-1"),
                    track(self.id.as_str(), "al-2"),
                ],
                next: Some(Continuation("p2".into())),
            },
        })
    }
    async fn album_tracks(&self, _: &AlbumId, next: &Continuation) -> Result<Page<Track>> {
        assert_eq!(next.0, "p2");
        Ok(Page::last(vec![track(self.id.as_str(), "al-3")]))
    }
    async fn artist(&self, id: &ArtistId) -> Result<ArtistDetails> {
        Ok(ArtistDetails {
            artist: Artist {
                id: id.clone(),
                name: "Someone".into(),
                artwork: vec![],
            },
            top_tracks: vec![track(self.id.as_str(), "top-1")],
            albums: Page::last(vec![album(AlbumId::new(self.id.clone(), "al").unwrap())]),
            similar: vec![],
        })
    }
    async fn playlist(&self, id: &PlaylistId) -> Result<Playlist> {
        if id.local() == "slow" {
            std::future::pending::<()>().await;
        }
        Ok(Playlist {
            id: id.clone(),
            title: "Mix".into(),
            owner: None,
            description: None,
            track_count: None,
            artwork: vec![],
            revision: None,
        })
    }

    /// An endless playlist: every page has 400 tracks and a next page.
    async fn playlist_tracks(
        &self,
        playlist: &PlaylistId,
        next: Option<&Continuation>,
    ) -> Result<Page<Track>> {
        let at = next.map_or(0, |c| c.0.parse().unwrap());
        let odd = |songs: &[&str], next: Option<usize>| {
            Ok(Page {
                items: songs.iter().map(|n| track("good", n)).collect(),
                next: next.map(|n| Continuation(n.to_string())),
            })
        };
        match (playlist.local(), at) {
            ("empty-cycle", _) => return odd(&[], Some(1)),
            ("empty-forever", at) => return odd(&[], Some(at + 1)),
            ("stuck", 0) | ("gap", 0) => return odd(&["one"], Some(1)),
            ("stuck", 1) => return odd(&["two"], Some(2)),
            ("stuck", _) => return odd(&[], Some(2)),
            ("gap", 1) => return odd(&[], Some(2)),
            ("gap", _) => return odd(&["two"], None),
            _ => {}
        }
        let page: usize = next.map_or(0, |c| c.0.parse().unwrap());
        let items = (0..400)
            .map(|i| track(self.id.as_str(), &format!("pl-{page}-{i}")))
            .collect();
        Ok(Page {
            items,
            next: Some(Continuation((page + 1).to_string())),
        })
    }
}

fn album(id: AlbumId) -> Album {
    Album {
        id,
        title: "Album".into(),
        artists: vec![],
        year: None,
        artwork: vec![],
        track_count: None,
    }
}

fn track(source: &str, n: &str) -> Track {
    Track {
        id: format!("{source}:{n}").parse().unwrap(),
        title: n.into(),
        artists: vec![],
        album: None,
        duration_ms: None,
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

fn source(id: &str, search: bool, fails: bool) -> Arc<Source> {
    Arc::new(Source {
        id: SourceId::new(id).unwrap(),
        search,
        fails,
    })
}

fn engine() -> (Engine, PlayerCommands) {
    let reg = Registry::new()
        .with_resolver(Arc::new(Resolver))
        .unwrap()
        .with_source(source("good", true, false))
        .unwrap()
        .with_source(source("down", true, true))
        .unwrap()
        .with_source(source("nosearch", false, false))
        .unwrap();
    let env = HostEnv {
        os: Os::Linux,
        device_id: DeviceId("test".into()),
        device_name: "test".into(),
        data_dir: fresh_data_dir(),
        cache_dir: "/tmp/c".into(),
        music_root: "/tmp/m".into(),
        library_dirs: vec![],
    };
    let lib = music_engine::Library::open_in_memory("test").unwrap();
    Engine::with_library(env, reg, lib)
}

fn query(text: &str) -> SearchQuery {
    SearchQuery {
        text: text.into(),
        kind: SearchKind::Tracks,
        continuation: None,
    }
}

/// The next command, skipping gapless preload traffic and the Pause that
/// silences the old song when another is chosen.
async fn next_load(cmds: &mut PlayerCommands) -> PlayerCommand {
    loop {
        let c = tokio::time::timeout(Duration::from_secs(5), cmds.0.recv())
            .await
            .expect("no player command")
            .unwrap();
        match c {
            PlayerCommand::Preload { .. } | PlayerCommand::ClearPreload | PlayerCommand::Pause => {
                continue;
            }
            other => return other,
        }
    }
}

fn loaded_title(e: &Engine, cmd: PlayerCommand) -> String {
    let PlayerCommand::Load { entry, .. } = cmd else {
        panic!("expected Load, got {cmd:?}");
    };
    let s = e.queue_snapshot();
    s.entries
        .iter()
        .find(|x| x.id == entry)
        .unwrap()
        .track
        .title
        .clone()
}

fn id(s: &str) -> TrackId {
    s.parse().unwrap()
}

#[tokio::test]
async fn search_asks_every_searchable_source_and_isolates_failures() {
    let (e, _c) = engine();
    let r = e.search(&query("q"), None).await;
    let ids: Vec<_> = r.iter().map(|r| r.source.as_str().to_owned()).collect();
    assert_eq!(
        ids,
        ["down", "good"],
        "stable registry order, searchable only"
    );
    assert!(matches!(r[0].result, Err(Error::RateLimited { .. })));
    assert_eq!(r[1].result.as_ref().unwrap().items.len(), 3);
    // Found tracks are remembered, so playing by ID doesn't need the source again.
    assert_eq!(
        e.library().track(&id("good:q-1")).unwrap().unwrap().title,
        "q-1"
    );
}

#[tokio::test]
async fn search_can_target_one_source() {
    let (e, _c) = engine();
    let only = SourceId::new("good").unwrap();
    let r = e.search(&query("q"), Some(&only)).await;
    assert_eq!(r.len(), 1);
    assert_eq!(r[0].source, only);
}

#[tokio::test]
async fn play_tracks_replaces_queue_and_starts_at_index() {
    let (e, mut c) = engine();
    e.play_tracks(&[id("good:a"), id("good:b"), id("good:c")], 1)
        .await
        .unwrap();
    assert_eq!(loaded_title(&e, next_load(&mut c).await), "b");
    assert_eq!(e.queue_snapshot().entries.len(), 3);

    // A second collection replaces the first.
    e.play_tracks(&[id("good:x")], 0).await.unwrap();
    assert_eq!(loaded_title(&e, next_load(&mut c).await), "x");
    assert_eq!(e.queue_snapshot().entries.len(), 1);
}

#[tokio::test]
async fn play_tracks_skips_tracks_it_cannot_find() {
    let (e, mut c) = engine();
    e.play_tracks(&[id("good:missing"), id("good:b")], 0)
        .await
        .unwrap();
    assert_eq!(loaded_title(&e, next_load(&mut c).await), "b");
    assert_eq!(e.queue_snapshot().entries.len(), 1);

    let err = e.play_tracks(&[id("good:missing")], 0).await.unwrap_err();
    assert!(matches!(err, Error::NotFound { .. }));
    assert!(e.play_tracks(&[], 0).await.is_err());
}

#[tokio::test]
async fn previous_goes_back_early_and_restarts_later() {
    let (e, mut c) = engine();
    e.play_tracks(&[id("good:a"), id("good:b")], 1)
        .await
        .unwrap();
    let PlayerCommand::Load { entry, .. } = next_load(&mut c).await else {
        panic!()
    };

    // 1 s in: back to "a".
    e.on_player_event(PlayerEvent::Position {
        entry,
        position_ms: 1_000,
        sampled_at_unix_ms: 0,
    })
    .await
    .unwrap();
    e.previous().await.unwrap();
    let back = next_load(&mut c).await;
    let PlayerCommand::Load { entry: a, .. } = back.clone() else {
        panic!()
    };
    assert_eq!(loaded_title(&e, back), "a");

    // 10 s into "a": restart it.
    e.on_player_event(PlayerEvent::Position {
        entry: a,
        position_ms: 10_000,
        sampled_at_unix_ms: 0,
    })
    .await
    .unwrap();
    e.previous().await.unwrap();
    assert!(matches!(
        next_load(&mut c).await,
        PlayerCommand::Seek { position_ms: 0 }
    ));
}

#[tokio::test]
async fn album_reads_every_page_and_remembers_tracks() {
    let (e, _c) = engine();
    let d = e
        .album(&AlbumId::new(SourceId::new("good").unwrap(), "al").unwrap())
        .await
        .unwrap();
    let titles: Vec<_> = d.tracks.items.iter().map(|t| t.title.as_str()).collect();
    assert_eq!(titles, ["al-1", "al-2", "al-3"]);
    assert!(d.tracks.next.is_none());
    assert!(e.library().track(&id("good:al-3")).unwrap().is_some());
}

#[tokio::test]
async fn artist_remembers_top_tracks() {
    let (e, _c) = engine();
    let d = e
        .artist(&ArtistId::new(SourceId::new("good").unwrap(), "ar").unwrap())
        .await
        .unwrap();
    assert_eq!(d.artist.name, "Someone");
    assert_eq!(d.albums.items.len(), 1);
    assert!(e.library().track(&id("good:top-1")).unwrap().is_some());
}

#[tokio::test]
async fn playlist_stops_at_the_track_cap() {
    let (e, _c) = engine();
    let v = e
        .playlist(&PlaylistId::new(SourceId::new("good").unwrap(), "big").unwrap())
        .await
        .unwrap();
    assert_eq!(v.tracks.len(), music_engine::MAX_COLLECTION_TRACKS);
    assert!(v.truncated);
    assert_eq!(v.playlist.title, "Mix");
}

#[tokio::test]
async fn browsing_an_unknown_source_fails_cleanly() {
    let (e, _c) = engine();
    let err = e
        .album(&AlbumId::new(SourceId::new("nowhere").unwrap(), "x").unwrap())
        .await
        .unwrap_err();
    assert!(matches!(err, Error::NotFound { .. }));
}

#[tokio::test(start_paused = true)]
async fn a_source_that_never_answers_times_out() {
    let (e, _c) = engine();
    let err = e
        .playlist(&PlaylistId::new(SourceId::new("good").unwrap(), "slow").unwrap())
        .await
        .unwrap_err();
    assert!(matches!(err, Error::Network { .. }));
}

#[tokio::test]
async fn home_puts_personal_shelves_first_and_isolates_failures() {
    let (e, _c) = engine();
    e.library().like(&track("good", "fav")).unwrap();
    let h = e.home().await;
    let ids: Vec<_> = h.shelves.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(
        ids,
        ["me:liked", "good:top"],
        "no history yet, so no recent shelf"
    );
    assert_eq!(h.failures.len(), 1);
    assert_eq!(h.failures[0].0.as_str(), "down");
    assert!(
        e.library().track(&id("good:hit")).unwrap().is_some(),
        "shelf songs can be played by ID"
    );
}

#[tokio::test]
async fn home_never_shows_banned_songs() {
    let (e, _c) = engine();
    for t in ["heard", "banned"] {
        e.library().like(&track("good", t)).unwrap();
        e.library()
            .record_listen(&music_library::ListenEvent {
                track: id(&format!("good:{t}")),
                played_at: 1,
                played_ms: 60_000,
                manual: true,
                device: "x".into(),
            })
            .unwrap();
    }
    e.block_track(&id("good:banned")).unwrap();
    e.block_track(&id("good:hit")).unwrap();
    let row = |h: &music_engine::HomeView, id: &str| -> Option<Vec<String>> {
        let s = h.shelves.iter().find(|s| s.id == id)?;
        let songs = s.items.iter().map(|i| match i {
            SearchItem::Track(t) => t.title.clone(),
            _ => panic!(),
        });
        Some(songs.collect())
    };
    let h = e.home().await;
    assert_eq!(row(&h, "me:recent").unwrap(), ["heard"]);
    assert_eq!(row(&h, "good:top"), None, "nothing left in the row");
    assert_eq!(row(&h, "me:liked").unwrap().len(), 2, "their own list");
}

#[tokio::test]
async fn thirty_seconds_of_play_counts_as_a_listen_once() {
    let (e, mut c) = engine();
    e.play_tracks(&[id("good:a")], 0).await.unwrap();
    let PlayerCommand::Load { entry, .. } = next_load(&mut c).await else {
        panic!()
    };
    e.on_player_event(PlayerEvent::State {
        entry: Some(entry),
        state: PlaybackState::Playing,
    })
    .await
    .unwrap();
    for ms in [0, 10_000, 31_000, 45_000] {
        e.on_player_event(PlayerEvent::Position {
            entry,
            position_ms: ms,
            sampled_at_unix_ms: 1_000_000 + ms,
        })
        .await
        .unwrap();
    }
    let h = e.library().history(None, 10).unwrap();
    assert_eq!(h.len(), 1, "recorded once, at the threshold");
    assert_eq!(h[0].event.track, id("good:a"));
    assert!(h[0].event.manual);
    let home = e.home().await;
    assert_eq!(home.shelves[0].id, "me:recent");
}

/// Each engine gets its own library, so a queue saved by one test is never
/// restored into another.
fn fresh_data_dir() -> std::path::PathBuf {
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let d = std::env::temp_dir().join(format!(
        "engine-test-{}-{}-{n}",
        env!("CARGO_CRATE_NAME"),
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[tokio::test]
async fn a_playlist_that_gets_nowhere_ends() {
    let (e, _c) = engine();
    let open = async |name: &str| {
        let id = PlaylistId::new(SourceId::new("good").unwrap(), name).unwrap();
        let answer = tokio::time::timeout(std::time::Duration::from_secs(5), e.playlist(&id));
        answer.await.expect("it never ends")
    };
    // The same empty page again and again, or ever new empty ones: nothing to show.
    for name in ["empty-cycle", "empty-forever"] {
        let err = open(name).await.unwrap_err();
        assert!(err.is_retryable(), "{name}: {err}");
    }
    // Songs, then nothing more: what came is shown as incomplete.
    let view = open("stuck").await.unwrap();
    assert_eq!((view.tracks.len(), view.truncated), (2, true));
    // An empty page in between is fine.
    let view = open("gap").await.unwrap();
    assert_eq!((view.tracks.len(), view.truncated), (2, false));
}

#[tokio::test]
async fn the_tapped_place_plays_even_if_its_song_is_there_twice() {
    let (e, _c) = engine();
    let ids = [id("good:a"), id("good:b"), id("good:a")];
    e.play_tracks(&ids, 2).await.unwrap();
    let q = e.queue_snapshot();
    assert_eq!(q.current, Some(q.entries[2].id));

    // A song before it is missing.
    let ids = [id("good:missing"), id("good:a"), id("good:b"), id("good:a")];
    e.play_tracks(&ids, 3).await.unwrap();
    let q = e.queue_snapshot();
    assert_eq!(q.current, Some(q.entries[2].id));

    // The tapped one is missing: the next one there is, or the first at the end.
    let ids = [id("good:a"), id("good:missing"), id("good:b")];
    e.play_tracks(&ids, 1).await.unwrap();
    let q = e.queue_snapshot();
    assert_eq!(q.current, Some(q.entries[1].id));
    let ids = [id("good:a"), id("good:b"), id("good:missing")];
    e.play_tracks(&ids, 2).await.unwrap();
    let q = e.queue_snapshot();
    assert_eq!(q.current, Some(q.entries[0].id));
}

#[tokio::test]
async fn a_file_on_the_device_shares_the_like_of_its_song() {
    let (e, _c) = engine();
    let by = |mut t: Track| {
        t.artists = vec![ArtistRef {
            id: None,
            name: "Drake".into(),
        }];
        t
    };
    // Known to the app only through its source, as a song in the music folders is.
    let file = id("good:file");
    let streamed = Track {
        title: "file".into(),
        ..by(track("down", "stream"))
    };
    e.library().like(&streamed).unwrap();
    assert!(
        e.liked_among(std::slice::from_ref(&file))
            .await
            .unwrap()
            .is_empty()
    );
    e.remember(&[by(track("good", "file"))]);
    let shown = [file.clone(), id("good:other"), id("gone:x")];
    let liked = e.liked_among(&shown).await.unwrap();
    assert_eq!(liked, shown[..1]);
    e.unlike(&file).await.unwrap();
    assert!(e.library().liked().unwrap().is_empty());

    // Liked itself, and never played.
    e.like(&id("good:own")).await.unwrap();
    let own = [id("good:own")];
    assert_eq!(e.liked_among(&own).await.unwrap(), own);
}
