//! Against a fake MusicBrainz on 127.0.0.1: ISRC first, the search fallback's
//! score and length checks, "busy" as an error, and what is sent.
#![allow(clippy::unwrap_used)]

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::{Path, Query, State};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use music_enricher::{Enricher, SongQuery};
use serde_json::{Value, json};

#[derive(Default)]
struct Fake {
    isrc: Option<Value>,
    search: Option<Value>,
    busy: bool,
    seen: Vec<String>,
}
type S = Arc<Mutex<Fake>>;

async fn isrc(State(s): State<S>, Path(code): Path<String>) -> Response {
    let mut f = s.lock().unwrap();
    f.seen.push(format!("isrc {code}"));
    match f.isrc.clone() {
        Some(v) => Json(v).into_response(),
        None => axum::http::StatusCode::NOT_FOUND.into_response(),
    }
}

async fn search(State(s): State<S>, Query(q): Query<HashMap<String, String>>) -> Response {
    let mut f = s.lock().unwrap();
    f.seen.push(format!("search {}", q["query"]));
    if f.busy {
        return Json(json!({"error": "The MusicBrainz web server is currently busy."}))
            .into_response();
    }
    Json(f.search.clone().unwrap_or(json!({"recordings": []}))).into_response()
}

async fn recording(State(s): State<S>, Path(id): Path<String>) -> Response {
    s.lock().unwrap().seen.push(format!("lookup {id}"));
    Json(json!({
        "id": id, "first-release-date": "2015-05-29",
        "artist-credit": [{"name": "Rajesh Murugesan"}],
        "relations": [{"type": "vocal", "artist": {"name": "Vijay Yesudas"}}]
    }))
    .into_response()
}

async fn serve(f: Fake) -> (String, S) {
    let s: S = Arc::new(Mutex::new(f));
    let app = Router::new()
        .route("/ws/2/isrc/{code}", get(isrc))
        .route("/ws/2/recording", get(search))
        .route("/ws/2/recording/{id}", get(recording))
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
        duration_ms: Some(301_000),
    }
}

fn enricher(base: &str) -> Enricher {
    Enricher::with_base("http://127.0.0.1:9", Duration::ZERO)
        .unwrap()
        .with_musicbrainz(base)
}

#[tokio::test]
async fn isrc_finds_the_recording_closest_in_length() {
    let (base, s) = serve(Fake {
        isrc: Some(json!({"recordings": [
            {"id": "far", "length": 200000},
            {"id": "near", "length": 301500}
        ]})),
        ..Fake::default()
    })
    .await;
    let c = enricher(&base)
        .credits(&song(), Some("INX001500001"))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(c.recording_id, "near");
    assert_eq!(c.singers, ["Vijay Yesudas"]);
    assert_eq!(c.year, Some(2015));
    assert_eq!(s.lock().unwrap().seen, ["isrc INX001500001", "lookup near"]);
}

#[tokio::test]
async fn search_needs_a_strong_match_of_the_right_length() {
    let (base, s) = serve(Fake {
        search: Some(json!({"recordings": [
            {"id": "weak", "score": 70, "title": "Malare", "length": 301000},
            {"id": "long", "score": 100, "title": "Malare", "length": 330000},
            {"id": "good", "score": 95, "title": "Malare", "length": 299500}
        ]})),
        ..Fake::default()
    })
    .await;
    let c = enricher(&base)
        .credits(&song(), None)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(c.recording_id, "good");
    let seen = s.lock().unwrap().seen.clone();
    // The video words are dropped and only the song is described.
    assert_eq!(
        seen[0],
        "search recording:\"Malare\" AND artist:\"Vijay Yesudas\""
    );
}

#[tokio::test]
async fn no_confident_match_is_none_and_busy_is_an_error() {
    let (base, _) = serve(Fake {
        search: Some(
            json!({"recordings": [{"id": "x", "score": 100, "title": "Malare", "length": 100000}]}),
        ),
        ..Fake::default()
    })
    .await;
    assert_eq!(enricher(&base).credits(&song(), None).await.unwrap(), None);

    let (base, _) = serve(Fake {
        busy: true,
        ..Fake::default()
    })
    .await;
    assert!(matches!(
        enricher(&base).credits(&song(), None).await,
        Err(music_enricher::Error::Network(_))
    ));
}
