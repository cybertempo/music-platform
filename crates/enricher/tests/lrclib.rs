//! Against a fake LRCLIB on 127.0.0.1: the exact match, the search fallback with
//! its length check, the User-Agent, the gap between requests, and errors.
#![allow(clippy::unwrap_used)]

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use music_enricher::{Enricher, Lyrics, SongQuery};
use serde_json::{Value, json};

#[derive(Default)]
struct Fake {
    get: Option<Value>,
    search: Vec<Value>,
    fail: bool,
    seen: Vec<(
        String,
        HashMap<String, String>,
        String,
        tokio::time::Instant,
    )>,
}

type S = Arc<Mutex<Fake>>;

fn record(path: &str, s: &S, q: HashMap<String, String>, h: &HeaderMap) -> Option<Response> {
    let mut f = s.lock().unwrap();
    let ua = h
        .get("user-agent")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .to_owned();
    f.seen
        .push((path.into(), q, ua, tokio::time::Instant::now()));
    f.fail
        .then(|| StatusCode::SERVICE_UNAVAILABLE.into_response())
}

async fn api_get(
    State(s): State<S>,
    Query(q): Query<HashMap<String, String>>,
    h: HeaderMap,
) -> Response {
    if let Some(r) = record("get", &s, q, &h) {
        return r;
    }
    match s.lock().unwrap().get.clone() {
        Some(v) => Json(v).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn api_search(
    State(s): State<S>,
    Query(q): Query<HashMap<String, String>>,
    h: HeaderMap,
) -> Response {
    if let Some(r) = record("search", &s, q, &h) {
        return r;
    }
    Json(Value::Array(s.lock().unwrap().search.clone())).into_response()
}

async fn serve(f: Fake) -> (String, S) {
    let s: S = Arc::new(Mutex::new(f));
    let app = Router::new()
        .route("/api/get", get(api_get))
        .route("/api/search", get(api_search))
        .with_state(s.clone());
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    (format!("http://{addr}"), s)
}

fn song() -> SongQuery {
    SongQuery {
        title: "Malare (Official Video)".into(),
        artist: "Vijay Yesudas".into(),
        album: Some("Premam".into()),
        duration_ms: Some(301_400),
    }
}

#[tokio::test]
async fn exact_match_returns_synced_lines_and_sends_only_the_song() {
    let (base, s) = serve(Fake {
        get: Some(json!({
            "trackName": "Malare", "duration": 301.0, "instrumental": false,
            "plainLyrics": "line one", "syncedLyrics": "[00:12.00] line one"
        })),
        ..Fake::default()
    })
    .await;
    let e = Enricher::with_base(&base, Duration::ZERO).unwrap();
    let got = e.lyrics(&song()).await.unwrap().unwrap();
    let Lyrics::Synced { lines, plain } = got else {
        panic!("not synced")
    };
    assert_eq!(lines[0].start_ms, 12_000);
    assert_eq!(plain.as_deref(), Some("line one"));

    let f = s.lock().unwrap();
    let (path, q, ua, _) = &f.seen[0];
    assert_eq!(path, "get");
    assert!(ua.starts_with("Xendale/"));
    let mut keys: Vec<&str> = q.keys().map(String::as_str).collect();
    keys.sort();
    assert_eq!(
        keys,
        ["album_name", "artist_name", "duration", "track_name"]
    );
    assert_eq!(q["duration"], "301");
}

#[tokio::test]
async fn search_fallback_uses_the_clean_title_and_checks_the_length() {
    let (base, s) = serve(Fake {
        search: vec![
            json!({"trackName": "Malare", "duration": 250.0, "plainLyrics": "wrong song"}),
            json!({"trackName": "Malare", "duration": 302.5, "plainLyrics": "right song"}),
        ],
        ..Fake::default()
    })
    .await;
    let e = Enricher::with_base(&base, Duration::ZERO).unwrap();
    let got = e.lyrics(&song()).await.unwrap();
    assert_eq!(
        got,
        Some(Lyrics::Plain {
            text: "right song".into()
        })
    );
    let f = s.lock().unwrap();
    assert_eq!(f.seen[1].0, "search");
    assert_eq!(f.seen[1].1["track_name"], "Malare");
}

#[tokio::test]
async fn nothing_close_enough_is_none_and_instrumental_is_reported() {
    let (base, _) = serve(Fake {
        search: vec![json!({"trackName": "Malare", "duration": 200.0, "plainLyrics": "x"})],
        ..Fake::default()
    })
    .await;
    let e = Enricher::with_base(&base, Duration::ZERO).unwrap();
    assert_eq!(e.lyrics(&song()).await.unwrap(), None);

    let (base, _) = serve(Fake {
        get: Some(json!({"trackName": "Theme", "duration": 301.0, "instrumental": true})),
        ..Fake::default()
    })
    .await;
    let e = Enricher::with_base(&base, Duration::ZERO).unwrap();
    assert_eq!(e.lyrics(&song()).await.unwrap(), Some(Lyrics::Instrumental));
}

#[tokio::test]
async fn a_down_service_is_an_error_not_a_miss() {
    let (base, _) = serve(Fake {
        fail: true,
        ..Fake::default()
    })
    .await;
    let e = Enricher::with_base(&base, Duration::ZERO).unwrap();
    assert!(matches!(
        e.lyrics(&song()).await,
        Err(music_enricher::Error::Network(_))
    ));
}

#[tokio::test]
async fn requests_are_spaced_by_the_gap() {
    let (base, s) = serve(Fake::default()).await;
    let gap = Duration::from_millis(120);
    let e = Arc::new(Enricher::with_base(&base, gap).unwrap());
    let a = tokio::spawn({
        let e = e.clone();
        async move { e.lyrics(&song()).await }
    });
    let b = tokio::spawn({
        let e = e.clone();
        async move { e.lyrics(&song()).await }
    });
    a.await.unwrap().unwrap();
    b.await.unwrap().unwrap();
    let f = s.lock().unwrap();
    assert_eq!(f.seen.len(), 4);
    for w in f.seen.windows(2) {
        assert!(w[1].3 - w[0].3 >= gap - Duration::from_millis(5));
    }
}
