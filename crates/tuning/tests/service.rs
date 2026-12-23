#![allow(clippy::unwrap_used)]
//! The whole feature against a local copy of the database.

use std::sync::{Arc, Mutex};

use axum::Router;
use axum::extract::Path;
use axum::http::StatusCode;
use music_core::{FilterContext, FilterSegment, compose_af};
use music_tuning::client::Client;
use music_tuning::db::Form;
use music_tuning::listen::{Answer, Focus};
use music_tuning::profiles::{Basis, Mode, Profiles};
use music_tuning::service::{Error, Host, Output, Service, Side, TestResult};
use music_tuning::{TuningFilter, client};

const INDEX: &str = "- [Moondrop Blessing 2](./oratory1990/in-ear/Moondrop%20Blessing%202) by oratory1990\n\
- [Buds One](./oratory1990/in-ear/Buds%20One) by oratory1990\n";

async fn file(Path(p): Path<String>) -> (StatusCode, String) {
    // Buds One has 6 dB too much around 200 Hz; the Blessing 2 stand-in has 3 dB of bass.
    let error = |f: f64| match p.as_str() {
        "oratory1990/in-ear/Buds One/Buds One.csv" => Some(6.0 * bell(f, 200.0)),
        "oratory1990/in-ear/Moondrop Blessing 2/Moondrop Blessing 2.csv" => {
            Some(3.0 * bell(f, 40.0))
        }
        _ => None,
    };
    if p == "INDEX.md" {
        return (StatusCode::OK, INDEX.into());
    }
    if error(100.0).is_none() {
        return (StatusCode::NOT_FOUND, String::new());
    }
    let mut s = "frequency,error_smoothed\n".to_owned();
    for i in 0..240 {
        let f = 20.0 * 2f64.powf(f64::from(i) / 24.0);
        s += &format!("{f:.2},{:.3}\n", error(f).unwrap());
    }
    (StatusCode::OK, s)
}

fn bell(f: f64, at: f64) -> f64 {
    (-(f / at).log2().powi(2)).exp()
}

#[derive(Clone, Default)]
struct Rec(Arc<Mutex<(Vec<String>, Profiles)>>);

impl Rec {
    /// The chain the player has now.
    fn af(&self) -> String {
        self.0.lock().unwrap().0.last().cloned().unwrap_or_default()
    }
}

impl Host for Rec {
    fn play_through(&self, f: Vec<FilterSegment>) {
        let af = compose_af(&[&TuningFilter(f)], &FilterContext::default()).unwrap();
        self.0.lock().unwrap().0.push(af);
    }
    fn save(&self, p: &Profiles) {
        self.0.lock().unwrap().1 = p.clone();
    }
    fn changed(&self) {}
}

fn out(name: &str) -> Output {
    Output {
        id: format!("bluetooth:{name}"),
        name: name.into(),
        kind: "bluetooth".into(),
    }
}

async fn service(dir: &std::path::Path) -> (Service<Rec>, Rec) {
    let app = Router::new().route("/{*path}", axum::routing::get(file));
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    let rec = Rec::default();
    let c = Client::with_base(&url, dir.into()).unwrap();
    (Service::new(c, rec.clone(), Profiles::default()), rec)
}

#[tokio::test]
async fn a_measured_pair_is_tuned_saved_and_follows_its_device() {
    let dir = tempfile::tempdir().unwrap();
    let (s, rec) = service(dir.path()).await;
    assert!(matches!(
        s.imitate(Some("Buds One"), None, true).await,
        Err(Error::NoOutput)
    ));
    s.set_output(out("Buds One"));
    assert_eq!(rec.af(), "");
    assert_eq!(s.guess(true).await.unwrap()[0].name, "Buds One");

    let sug = s.suggest("Buds One", true).await.unwrap();
    assert_eq!(sug.len(), 1);
    assert_eq!(sug[0].model, "Moondrop Blessing 2");

    let saved = s
        .imitate(Some("Buds One"), Some(&sug[0].model), true)
        .await
        .unwrap();
    let q = saved.quality.unwrap();
    assert!(q.after_db < 0.5 && q.before_db > 1.0, "{q:?}");
    let tuned = rec.af();
    assert!(tuned.starts_with("format=format=doublep,@fx:lavfi=[equalizer="));
    // Nothing but the one filter Android has.
    assert!(!tuned.contains("volume") && !tuned.contains("shelf"));

    s.compare(true).unwrap();
    assert!(rec.af() != tuned && rec.af().matches("equalizer").count() <= 1);
    s.compare(false).unwrap();
    assert_eq!(rec.af(), tuned);

    // Another device connects: its sound is untouched. Back again: tuned again.
    s.set_output(out("Kitchen speaker"));
    assert_eq!(rec.af(), "");
    s.set_output(out("Buds One"));
    assert_eq!(rec.af(), tuned);

    // Noise cancelling is another sound, with its own (still empty) tuning.
    s.set_mode(Mode::NoiseCancelling).unwrap();
    assert_eq!(rec.af(), "");
    s.set_mode(Mode::Normal).unwrap();
    s.set_enabled(false).unwrap();
    assert_eq!(rec.af(), "");
    s.set_enabled(true).unwrap();
    assert_eq!(rec.af(), tuned);

    // A restart with no network plays the same.
    let stored = rec.0.lock().unwrap().1.clone();
    let rec2 = Rec::default();
    let c = Client::with_base("http://127.0.0.1:1", dir.path().join("none")).unwrap();
    let s2 = Service::new(c, rec2.clone(), stored);
    s2.set_output(out("Buds One"));
    assert_eq!(rec2.af(), tuned);

    s.remove().unwrap();
    assert_eq!(rec.af(), "");
    assert_eq!(rec.0.lock().unwrap().1, Profiles::default());
}

#[tokio::test]
async fn an_unmeasured_device_is_tuned_by_ear_then_imitates() {
    let dir = tempfile::tempdir().unwrap();
    let (s, rec) = service(dir.path()).await;
    s.set_output(out("Buds Nine"));
    assert!(s.guess(true).await.unwrap().is_empty());
    assert!(matches!(
        s.imitate(None, Some("Moondrop Blessing 2"), true).await,
        Err(Error::NeedsTest)
    ));
    assert_eq!(s.references(Form::Earbud, true).await.unwrap().len(), 1);

    s.start_test(7).unwrap();
    let mut seen = Vec::new();
    while let Some(t) = s.view().test {
        seen.push(t.focus);
        s.play_side(Side::A).unwrap();
        let a = rec.af();
        s.play_side(Side::B).unwrap();
        let b = rec.af();
        assert_ne!(a, b);
        // Likes bass: picks the side with the larger 45 Hz gain; in the last round, the
        // side with the filters.
        let bass = |af: &str| -> f64 {
            af.split("f=45:t=q:w=0.5:g=")
                .nth(1)
                .and_then(|x| x.split([',', ']']).next()?.parse().ok())
                .unwrap_or(0.0)
        };
        s.answer(match t.focus {
            Focus::Bass | Focus::Final if bass(&a) > bass(&b) => Answer::A,
            Focus::Bass | Focus::Final => Answer::B,
            _ => Answer::Same,
        })
        .unwrap();
    }
    // Three rounds on bass, one on each part that sounded the same, one to confirm.
    assert_eq!(seen.len(), 7);
    assert_eq!(seen.last(), Some(&Focus::Final));
    assert_eq!(s.view().last_test, Some(TestResult::Applied));
    let by_ear = rec.af();
    let saved = s.view().profile.current().cloned().unwrap();
    assert_eq!((saved.basis, saved.quality), (Basis::Estimate, None));

    let like = s
        .imitate(None, Some("Moondrop Blessing 2"), true)
        .await
        .unwrap();
    assert_eq!(like.basis, Basis::Estimate);
    assert_ne!(rec.af(), by_ear);
    // Back to the plain result without another test.
    s.imitate(None, None, true).await.unwrap();
    assert_eq!(rec.af(), by_ear);
}

#[tokio::test]
async fn unplugging_during_a_test_ends_it_and_restores_the_sound() {
    let dir = tempfile::tempdir().unwrap();
    let (s, rec) = service(dir.path()).await;
    s.set_output(out("Buds Nine"));
    s.start_test(1).unwrap();
    assert_ne!(rec.af(), "");
    s.set_output(out("Phone"));
    assert_eq!(rec.af(), "");
    assert!(s.view().test.is_none());
    assert!(matches!(s.answer(Answer::A), Err(Error::NoTest)));
}

#[tokio::test]
async fn a_slow_choice_never_lands_on_the_next_device() {
    let dir = tempfile::tempdir().unwrap();
    let (s, rec) = service(dir.path()).await;
    s.set_output(out("Buds One"));
    let (r, ()) = tokio::join!(s.imitate(Some("Buds One"), None, true), async {
        s.set_output(out("Phone"));
    });
    assert!(matches!(r, Err(Error::Superseded)));
    assert_eq!(rec.af(), "");
}

#[tokio::test]
async fn online_lookups_off_is_respected() {
    let dir = tempfile::tempdir().unwrap();
    let (s, _) = service(dir.path()).await;
    s.set_output(out("Buds One"));
    assert!(matches!(
        s.search("buds", 5, false).await,
        Err(Error::Client(client::Error::OnlineOff))
    ));
}
