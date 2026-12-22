use super::*;

fn item(json: serde_json::Value) -> TrackItem {
    serde_json::from_value(json).unwrap()
}

fn sample_track() -> TrackItem {
    item(serde_json::json!({
        "id": "Jb6gcoR266U",
        "name": "Malare",
        "duration": 245,
        "cover": [{"url": "https://lh3.example.invalid/a=w120", "width": 120, "height": 120},
                  {"url": "https://lh3.example.invalid/a=w544", "width": 544, "height": 544}],
        "artists": [{"id": "UCabc", "name": "Vijay Yesudas"}, {"id": null, "name": "Rajesh Murugesan"}],
        "artist_id": "UCabc",
        "album": {"id": "MPREb_xyz", "name": "Premam"},
        "view_count": null,
        "track_type": "track",
        "track_nr": 3,
        "by_va": false
    }))
}

#[test]
fn source_id_is_valid() {
    assert_eq!(source_id().as_str(), "ytmusic");
}

#[test]
fn maps_a_track() {
    let t = track(&sample_track());
    assert_eq!(t.id.to_string(), "ytmusic:Jb6gcoR266U");
    assert_eq!(t.title, "Malare");
    assert_eq!(t.duration_ms, Some(245_000));
    assert_eq!(t.track_number, Some(3));
    assert_eq!(t.artist_line(), "Vijay Yesudas, Rajesh Murugesan");
    assert_eq!(
        t.artists[0].id.as_ref().unwrap().to_string(),
        "ytmusic:UCabc"
    );
    assert!(t.artists[1].id.is_none());
    let album = t.album.clone().unwrap();
    assert_eq!(album.title, "Premam");
    assert_eq!(album.id.unwrap().to_string(), "ytmusic:MPREb_xyz");
    assert_eq!(t.best_artwork(Some(500)).unwrap().width, Some(544));
    assert!(!is_video(&sample_track()));
}

#[test]
fn video_ids_are_checked() {
    assert!(video(&"ytmusic:Jb6gcoR266U".parse().unwrap()).is_ok());
    assert!(video(&"ytmusic:short".parse().unwrap()).is_err());
    assert!(video(&"ytmusic:Jb6gcoR26/U".parse().unwrap()).is_err());
}

#[test]
fn continuation_round_trips_and_rejects_garbage() {
    let c = Cont {
        endpoint: Endpoint::MusicSearch,
        token: "abc".into(),
        visitor: Some("v".into()),
    };
    assert_eq!(Cont::decode(&c.encode()).unwrap(), c);
    assert!(Cont::decode(&Continuation("nope".into())).is_err());
}

#[test]
fn errors_map_to_engine_errors() {
    use std::borrow::Cow;
    assert!(matches!(
        map_err(RpError::HttpStatus(429, Cow::Borrowed("slow down"))),
        Error::RateLimited { .. }
    ));
    let blocked = map_err(RpError::HttpStatus(403, Cow::Borrowed("no")));
    assert!(matches!(blocked, Error::BlockedByProvider { .. }));
    assert!(blocked.should_fall_back());
    assert!(map_err(RpError::Http(Cow::Borrowed("dns"))).is_retryable());
    assert!(matches!(
        map_err(RpError::Extraction(ExtractionError::Unavailable {
            reason: UnavailabilityReason::IpBan,
            msg: "bot".into(),
        })),
        Error::BlockedByProvider { .. }
    ));
    assert!(matches!(
        map_err(RpError::Extraction(ExtractionError::InvalidData(
            Cow::Borrowed("x")
        ))),
        Error::ExtractorOutdated { .. }
    ));
    assert!(matches!(
        map_err(RpError::Extraction(ExtractionError::NotFound {
            id: "x".into(),
            msg: Cow::Borrowed("gone"),
        })),
        Error::NotFound { .. }
    ));
}

#[test]
fn builds_without_network() {
    let dir = std::env::temp_dir().join("ytmusic-source-test");
    let s = YtMusicSource::new(&dir).unwrap();
    assert!(s.capabilities().search);
    assert_eq!(s.display_name(), "YouTube Music");
}

/// Talks to YouTube Music. Not run in CI (needs a network YouTube doesn't block):
/// `cargo test -p source-ytmusic -- --ignored`
#[tokio::test]
#[ignore = "needs YouTube Music network access"]
async fn live_search_album_artist_radio() {
    let s = YtMusicSource::new(std::env::temp_dir().join("ytmusic-live")).unwrap();
    let q = SearchQuery {
        text: "malare premam".into(),
        kind: SearchKind::Tracks,
        continuation: None,
    };
    let p = s.search(&q).await.unwrap();
    let SearchItem::Track(t) = &p.items[0] else {
        panic!("first result is not a track")
    };
    println!("first: {} - {}", t.artist_line(), t.title);
    assert!(p.next.is_some(), "search should page");
    let more = s
        .search(&SearchQuery {
            continuation: p.next.clone(),
            ..q
        })
        .await
        .unwrap();
    assert!(!more.items.is_empty());
    let radio = s.radio(&t.id, None).await.unwrap();
    assert!(radio.items.len() > 5);
    if let Some(album) = t.album.as_ref().and_then(|a| a.id.clone()) {
        let a = s.album(&album).await.unwrap();
        assert!(!a.tracks.items.is_empty());
    }
    if let Some(artist) = t.artists.iter().find_map(|a| a.id.clone()) {
        let a = s.artist(&artist).await.unwrap();
        assert!(!a.top_tracks.is_empty());
    }
}

/// rustypipe 0.11.4 panics when it can't reach YouTube (visitor data). The source
/// must turn that into an error. Where YouTube is reachable this just searches.
#[tokio::test]
async fn unreachable_network_is_an_error_not_a_panic() {
    let s = YtMusicSource::new(std::env::temp_dir().join("ytmusic-offline")).unwrap();
    let r = s
        .search(&SearchQuery {
            text: "test".into(),
            kind: SearchKind::Tracks,
            continuation: None,
        })
        .await;
    if let Err(e) = r {
        assert!(e.is_retryable() || e.should_fall_back(), "{e:?}");
    }
}
