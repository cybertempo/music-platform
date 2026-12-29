#![allow(clippy::unwrap_used)]
//! The downloader against a local server: fallbacks, copies and offline use.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use axum::Router;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use music_tuning::{Client, Error};

const INDEX: &str = "- [Acme One](./Rtings/HMS%20II.3%20over-ear/Acme%20One) by Rtings on HMS II.3\n\
- [Acme Two](./crinacle/711%20in-ear/Acme%20Two) by crinacle on 711\n\
- [Gone](./crinacle/711%20in-ear/Gone) by crinacle on 711\n";

fn line(i: i32) -> f64 {
    20.0 * 2f64.powf(f64::from(i) / 6.0)
}

async fn file(State(hits): State<Arc<AtomicU32>>, Path(p): Path<String>) -> (StatusCode, String) {
    hits.fetch_add(1, Ordering::SeqCst);
    match p.as_str() {
        "INDEX.md" => (StatusCode::OK, INDEX.into()),
        "Rtings/HMS II.3 over-ear/Acme One/Acme One.csv" => {
            let mut s = "frequency,raw,error_smoothed\n".to_owned();
            (0..60).for_each(|i| s += &format!("{},1,2\n", line(i)));
            (StatusCode::OK, s)
        }
        "crinacle/711 in-ear/Acme Two/Acme Two GraphicEQ.txt" => {
            let p: Vec<_> = (0..60).map(|i| format!("{} -3", line(i))).collect();
            (StatusCode::OK, format!("GraphicEQ: {}", p.join("; ")))
        }
        _ => (StatusCode::NOT_FOUND, "404: Not Found".into()),
    }
}

async fn serve() -> (String, Arc<AtomicU32>) {
    let hits = Arc::new(AtomicU32::new(0));
    let app = Router::new()
        .route("/{*path}", axum::routing::get(file))
        .with_state(hits.clone());
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    (url, hits)
}

#[tokio::test]
async fn curves_come_from_either_format_and_are_kept() {
    let (url, hits) = serve().await;
    let dir = tempfile::tempdir().unwrap();
    let c = Client::with_base(&url, dir.path().join("tuning")).unwrap();
    let db = c.database(true).await.unwrap();
    let (one, two) = (db.get("Acme One").unwrap(), db.get("Acme Two").unwrap());
    let a = c.curve(&one.measurements[0], true).await.unwrap();
    assert_eq!(a.values()[0], 2.0);
    let b = c.curve(&two.measurements[0], true).await.unwrap();
    assert_eq!(b.values()[0], 3.0);
    let gone = &db.get("Gone").unwrap().measurements[0];
    assert!(matches!(c.curve(gone, true).await, Err(Error::Unexpected)));

    // Another start with online lookups off: everything used before still works.
    let before = hits.load(Ordering::SeqCst);
    let c = Client::with_base(&url, dir.path().join("tuning")).unwrap();
    assert_eq!(c.database(false).await.unwrap().len(), 3);
    assert_eq!(c.curve(&two.measurements[0], false).await.unwrap(), b);
    assert!(matches!(c.curve(gone, false).await, Err(Error::OnlineOff)));
    assert_eq!(hits.load(Ordering::SeqCst), before);
}

#[tokio::test]
async fn no_copy_and_no_network_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let c = Client::with_base("http://127.0.0.1:1", dir.path().into()).unwrap();
    assert!(matches!(c.database(false).await, Err(Error::OnlineOff)));
    assert!(matches!(c.database(true).await, Err(Error::Network(_))));
}

#[tokio::test]
async fn a_swollen_copy_is_not_read_but_downloaded_again() {
    let (url, hits) = serve().await;
    let dir = tempfile::tempdir().unwrap();
    let c = Client::with_base(&url, dir.path().into()).unwrap();
    c.database(true).await.unwrap();
    let copies: Vec<_> = std::fs::read_dir(dir.path()).unwrap().flatten().collect();
    assert_eq!(copies.len(), 1);
    // Still a readable list, just far too long.
    let long = INDEX.repeat(9 * 1024 * 1024 / INDEX.len());
    std::fs::write(copies[0].path(), long).unwrap();

    let before = hits.load(Ordering::SeqCst);
    let c = Client::with_base(&url, dir.path().into()).unwrap();
    assert!(matches!(c.database(false).await, Err(Error::OnlineOff)));
    assert_eq!(c.database(true).await.unwrap().len(), 3);
    assert_eq!(hits.load(Ordering::SeqCst), before + 1);
}

#[tokio::test]
async fn fetching_the_same_file_twice_at_once_keeps_one_whole_copy() {
    let (url, _) = serve().await;
    let dir = tempfile::tempdir().unwrap();
    let new = || Client::with_base(&url, dir.path().into()).unwrap();
    let (a, b, c) = (new(), new(), new());
    let (a, b, c) = tokio::join!(a.database(true), b.database(true), c.database(true));
    assert!(a.is_ok() && b.is_ok() && c.is_ok());
    let names: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .flatten()
        .map(|e| e.file_name())
        .collect();
    assert_eq!(names.len(), 1, "{names:?}");
    assert_eq!(new().database(false).await.unwrap().len(), 3);
}
