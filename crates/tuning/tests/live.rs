#![allow(clippy::unwrap_used)]
//! Against the real AutoEq files. Run by hand:
//! `cargo test -p music-tuning --release --test live -- --ignored --nocapture`

use music_tuning::{Client, Form, db::best_pair, refs, tune::make_like};

#[tokio::test]
#[ignore = "downloads from GitHub"]
async fn real_headphones() {
    let dir = tempfile::tempdir().unwrap();
    let c = Client::new(dir.path().into()).unwrap();
    let db = c.database(true).await.unwrap();
    println!("{} models", db.len());
    assert!(db.len() > 5000);
    assert!(db.guess("realme Buds Air 8").is_empty());

    for form in [Form::InEar, Form::OverEar] {
        // Every reference must still exist under the name we use.
        assert_eq!(refs::references(&db, form).len(), 10, "{form:?}");
    }

    for name in [
        "realme Buds Air 7 Pro (ANC on)",
        "Moondrop Chu",
        "Sony WH-1000XM4",
        "Apple AirPods (2nd generation)",
    ] {
        let Some(device) = db.get(name) else {
            println!("{name}: not listed");
            continue;
        };
        let mine = c.curve(&device.measurements[0], true).await.unwrap();
        let mut curves = Vec::new();
        for r in refs::references(&db, device.form()) {
            curves.push((
                r.name.clone(),
                c.curve(&r.measurements[0], true).await.unwrap(),
            ));
        }
        println!("\n{name} ({})", device.source());
        for s in refs::rank(&mine, &curves) {
            let (a, b) = best_pair(device, db.get(&s.model).unwrap());
            let (a, b) = (
                c.curve(a, true).await.unwrap(),
                c.curve(b, true).await.unwrap(),
            );
            let start = std::time::Instant::now();
            let (t, m) = make_like(&a, &b);
            println!(
                "  {:36} expected {:>5} → {:<5} got {:>5} → {:<5} bass_limited={} {} bands, preamp {} dB, {:?}",
                s.model,
                s.expected.before_db,
                s.expected.after_db,
                m.before_db,
                m.after_db,
                m.bass_limited,
                t.bands.len(),
                t.preamp_db,
                start.elapsed()
            );
            assert!(t.response().max() + t.preamp_db <= 0.0);
            assert!(m.after_db <= m.before_db);
        }
    }
}
