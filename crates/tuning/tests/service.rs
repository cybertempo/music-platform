#![allow(clippy::unwrap_used)]
//! The whole feature against a local copy of the database.

use std::sync::{Arc, Mutex};

use axum::Router;
use axum::extract::Path;
use axum::http::StatusCode;
use music_core::{FilterContext, FilterSegment, compose_af};
use music_tuning::client::Client;
use music_tuning::db::Form;
use music_tuning::hearing::{Ear, Problem};
use music_tuning::listen::{Answer, Focus};
use music_tuning::profiles::{Basis, Mode, Profiles, Target};
use music_tuning::safety::{Listening, Warning};
use music_tuning::service::{CheckResult, Error, Host, Output, Service, Side, TestResult};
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
    fn save_listening(&self, _: &Listening) {}
    fn changed(&self) {}
}

fn model(name: &str) -> Target {
    Target::Model(name.into())
}

fn out(name: &str) -> Output {
    Output {
        id: format!("bluetooth:{name}"),
        name: name.into(),
        kind: "bluetooth".into(),
    }
}

/// Takes the test as someone who always wants more bass. Returns the last question.
fn love_bass(s: &Service<Rec>, rec: &Rec) -> Focus {
    let bass = |af: &str| -> f64 {
        let mut sum = 0.0;
        for filter in af.split("equalizer=").skip(1) {
            let value = |key: &str| -> f64 {
                let rest = filter.split(key).nth(1).unwrap();
                let end = rest.find([':', ',', ']']).unwrap();
                rest[..end].parse().unwrap()
            };
            // The level filter is centred on 1 kHz.
            if value("f=") < 100.0 {
                sum += value("g=");
            }
        }
        sum
    };
    let mut last = Focus::Bass;
    while let Some(t) = s.view().test {
        last = t.focus;
        s.play_side(Side::A).unwrap();
        let a = rec.af();
        s.play_side(Side::B).unwrap();
        let b = rec.af();
        assert_ne!(a, b);
        s.answer(match bass(&a) - bass(&b) {
            d if d > 0.5 => Answer::A,
            d if d < -0.5 => Answer::B,
            _ => Answer::Same,
        })
        .unwrap();
    }
    last
}

async fn service(dir: &std::path::Path) -> (Service<Rec>, Rec) {
    let app = Router::new().route("/{*path}", axum::routing::get(file));
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    let rec = Rec::default();
    let c = Client::with_base(&url, dir.into()).unwrap();
    (
        Service::new(c, rec.clone(), Profiles::default(), Listening::default()),
        rec,
    )
}

#[tokio::test]
async fn a_measured_pair_is_tuned_saved_and_follows_its_device() {
    let dir = tempfile::tempdir().unwrap();
    let (s, rec) = service(dir.path()).await;
    assert!(matches!(
        s.imitate(Some("Buds One"), &Target::Neutral, true).await,
        Err(Error::NoOutput)
    ));
    s.set_output(out("Buds One"));
    assert_eq!(rec.af(), "");
    assert_eq!(s.guess(true).await.unwrap()[0].name, "Buds One");

    let sug = s.suggest("Buds One", true).await.unwrap();
    assert_eq!(sug.len(), 1);
    assert_eq!(sug[0].model, "Moondrop Blessing 2");

    let saved = s
        .imitate(Some("Buds One"), &model(&sug[0].model), true)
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
    let s2 = Service::new(c, rec2.clone(), stored, Listening::default());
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
        s.imitate(None, &model("Moondrop Blessing 2"), true).await,
        Err(Error::NeedsTest)
    ));
    assert_eq!(s.references(Form::Earbud, true).await.unwrap().len(), 1);

    s.start_test(7, true).await.unwrap();
    assert_eq!(love_bass(&s, &rec), Focus::Final);
    assert_eq!(s.view().last_test, Some(TestResult::Applied));
    let by_ear = rec.af();
    let saved = s.view().profile.current().cloned().unwrap();
    assert_eq!((saved.basis, saved.quality), (Basis::Estimate, None));

    let like = s
        .imitate(None, &model("Moondrop Blessing 2"), true)
        .await
        .unwrap();
    assert_eq!(like.basis, Basis::Estimate);
    assert_ne!(rec.af(), by_ear);
    // Back to the plain result without another test.
    s.imitate(None, &Target::Mine, true).await.unwrap();
    assert_eq!(rec.af(), by_ear);

    // The result message goes away with the next choice.
    assert_eq!(s.view().last_test, None);
    s.start_test(7, true).await.unwrap();
    love_bass(&s, &rec);
    assert_eq!(s.view().last_test, Some(TestResult::Applied));
    s.remove().unwrap();
    assert_eq!(s.view().last_test, None);
}

#[tokio::test]
async fn unplugging_during_a_test_ends_it_and_restores_the_sound() {
    let dir = tempfile::tempdir().unwrap();
    let (s, rec) = service(dir.path()).await;
    s.set_output(out("Buds Nine"));
    s.start_test(1, true).await.unwrap();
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
    let (r, ()) = tokio::join!(s.imitate(Some("Buds One"), &Target::Neutral, true), async {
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

#[tokio::test]
async fn taste_found_on_one_measured_device_carries_to_another() {
    let dir = tempfile::tempdir().unwrap();
    let (s, rec) = service(dir.path()).await;
    s.set_output(out("Buds One"));
    assert!(matches!(
        s.imitate(Some("Buds One"), &Target::Mine, true).await,
        Err(Error::NoTaste)
    ));
    s.imitate(Some("Buds One"), &Target::Neutral, true)
        .await
        .unwrap();
    let neutral = rec.af();
    s.start_test(3, true).await.unwrap();
    assert_eq!(love_bass(&s, &rec), Focus::Final);
    let v = s.view();
    assert_eq!(v.last_test, Some(TestResult::Applied));
    let mine = v.profile.current().cloned().unwrap();
    assert_eq!(mine.target, Target::Mine);
    assert!(matches!(mine.basis, Basis::Measured { .. }));
    let taste = v.listener.taste.unwrap();
    assert!(taste.gains[0] > 1.5, "{taste:?}");
    assert_ne!(rec.af(), neutral);

    s.set_output(out("Blessing"));
    let other = s
        .imitate(Some("Moondrop Blessing 2"), &Target::Mine, true)
        .await
        .unwrap();
    assert!(other.quality.unwrap().after_db < 0.6);
    // Already 3 dB of bass there, so less has to be added.
    assert!(other.tuning.response().values()[24] < mine.tuning.response().values()[24]);
    // Choosing neutral again keeps the taste for later.
    s.imitate(Some("Moondrop Blessing 2"), &Target::Neutral, true)
        .await
        .unwrap();
    assert!(s.view().listener.taste.is_some());
}

#[tokio::test]
async fn a_weaker_ear_is_helped_on_headphones_only() {
    let dir = tempfile::tempdir().unwrap();
    let (s, rec) = service(dir.path()).await;
    s.set_output(Output {
        id: "speaker".into(),
        name: "This device".into(),
        kind: "speaker".into(),
    });
    assert!(matches!(s.start_check(1), Err(Error::NeedsHeadphones)));
    s.set_output(out("Buds Nine"));
    s.start_check(1).unwrap();
    while let Some(c) = s.view().check {
        let weak = c.beep.ear == Some(Ear::Right) && c.beep.hz > 3000.0;
        let hears = if weak { -30.0 } else { -60.0 };
        s.answer_check(c.beep.level_db.is_some_and(|l| l >= hears))
            .unwrap();
    }
    assert_eq!(
        s.view().last_check,
        Some(CheckResult::Done {
            helps: true,
            large_difference: true
        })
    );
    let helped = rec.af();
    assert!(helped.contains(":c=FR") && !helped.contains(":c=FL"));
    s.compare(true).unwrap();
    assert!(!rec.af().contains(":c=FR"));
    s.set_speaker(true).unwrap();
    assert_eq!(rec.af(), "");
    s.set_speaker(false).unwrap();
    assert_eq!(rec.af(), helped);
    s.set_hearing_enabled(false).unwrap();
    assert_eq!(rec.af(), "");
    s.set_hearing_enabled(true).unwrap();
    s.remove_hearing().unwrap();
    assert_eq!(rec.af(), "");
    assert_eq!(rec.0.lock().unwrap().1, Profiles::default());
}

#[tokio::test]
async fn loud_music_warns_on_headphones_and_counts_the_tuning() {
    let dir = tempfile::tempdir().unwrap();
    let (s, _) = service(dir.path()).await;
    let play = |volume: f64| {
        for i in 0..12 {
            s.played(1_700_000_000 + i * 10, 10.0, volume);
        }
        s.view().safety
    };
    s.set_output(out("Buds One"));
    let v = play(-14.0);
    assert_eq!(
        (v.level_db, v.warning),
        (Some(86.0), Some(Warning::TooLoud))
    );
    s.dismiss_warning();
    assert_eq!(s.view().safety.warning, None);
    // The tuning leaves room for its boosts, so it plays quieter.
    s.imitate(Some("Buds One"), &model("Moondrop Blessing 2"), true)
        .await
        .unwrap();
    s.set_warnings(true, 85.0);
    let v = play(-14.0);
    assert!(v.level_db.unwrap() < 85.0, "{v:?}");
    assert_eq!(v.warning, None);
    s.set_speaker(true).unwrap();
    assert_eq!(play(0.0).level_db, None);
    s.set_speaker(false).unwrap();
    s.set_warnings(false, 85.0);
    assert_eq!(play(0.0).warning, None);
}

#[tokio::test]
async fn a_hearing_check_ends_when_the_output_is_a_speaker_after_all() {
    let dir = tempfile::tempdir().unwrap();
    let (s, _) = service(dir.path()).await;
    s.set_output(out("Buds One"));
    s.start_check(1).unwrap();
    s.set_speaker(true).unwrap();
    assert!(s.view().check.is_none());
    // An answer to the last beep comes too late, and it stays over.
    assert!(s.answer_check(true).is_err());
    s.set_speaker(false).unwrap();
    assert!(s.view().check.is_none());
    s.start_check(2).unwrap();
}

#[tokio::test]
async fn a_changed_volume_starts_the_hearing_check_over() {
    let dir = tempfile::tempdir().unwrap();
    let (s, _) = service(dir.path()).await;
    s.set_output(out("Buds One"));
    assert!(s.check_volume_changed(1).is_err());
    s.start_check(1).unwrap();
    let check = || s.view().check.unwrap();
    // While it is being set, a change is what is wanted.
    s.check_volume_changed(1).unwrap();
    assert!(check().setting_volume && !check().volume_changed);
    s.answer_check(true).unwrap();
    s.answer_check(true).unwrap();
    assert_eq!((check().setting_volume, check().number), (false, 2));
    s.check_volume_changed(2).unwrap();
    assert!(check().setting_volume && check().volume_changed);
    s.answer_check(true).unwrap();
    assert_eq!((check().volume_changed, check().number), (false, 1));
}

/// A check that stops early says why, and can be started again.
#[tokio::test]
async fn a_stopped_hearing_check_gives_a_reason_and_starts_again() {
    let dir = tempfile::tempdir().unwrap();
    let (s, _) = service(dir.path()).await;
    s.set_output(out("Buds One"));
    for heard in [true, false] {
        s.start_check(1).unwrap();
        assert!(s.view().last_check.is_none(), "the last reason is gone");
        s.answer_check(true).unwrap();
        while s.view().check.is_some() {
            s.answer_check(heard).unwrap();
        }
        let why = if heard {
            Problem::Guessing
        } else {
            Problem::TooQuiet
        };
        assert_eq!(s.view().last_check, Some(CheckResult::Failed(why)));
    }
    s.start_check(1).unwrap();
    assert!(s.view().check.unwrap().setting_volume);
}
