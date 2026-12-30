#![allow(clippy::unwrap_used)]
use music_core::{FilterContext, compose_af};
use music_equalizer::{CUSTOM, Equalizer, EqualizerFilter, Error, FLAT, Settings};

/// What the player is told to do.
fn af(eq: &Equalizer) -> String {
    compose_af(
        &[&EqualizerFilter(eq.segments())],
        &FilterContext::default(),
    )
    .unwrap()
}

#[test]
fn off_or_flat_leaves_the_sound_untouched() {
    let mut eq = Equalizer::default();
    assert_eq!(af(&eq), "");
    eq.set_enabled(true);
    assert_eq!(af(&eq), "", "flat");
    eq.set_bypass(true);
    assert_eq!(af(&eq), "", "flat, compared");
    eq.select("Bass boost").unwrap();
    assert_ne!(af(&eq), "");
    eq.set_enabled(false);
    assert_eq!(af(&eq), "", "off");
    assert_eq!(eq.level_db(), 0.0);
    // The choice is still there when it is turned on again.
    assert_eq!(eq.view().profile, "Bass boost");
}

#[test]
fn moving_a_band_plays_it_and_starts_a_custom_curve() {
    let mut eq = Equalizer::default();
    eq.select("Warm").unwrap();
    eq.set_band(5, 3.5).unwrap();
    let v = eq.view();
    assert!(v.enabled && v.unsaved);
    assert_eq!(v.profile, CUSTOM);
    assert_eq!((v.gains[0], v.gains[5]), (2.0, 3.5), "starts from Warm");
    let af = af(&eq);
    assert!(af.contains("equalizer=f=1000:t=q:w=1.41:g=3.5"), "{af}");
    assert_eq!(af.matches("lavfi").count(), 1, "one graph");
    assert!(eq.set_band(10, 0.0).is_err());
    for wrong in [12.5, -13.0, f64::NAN, f64::INFINITY] {
        assert!(eq.set_band(0, wrong).is_err());
    }
}

#[test]
fn a_saved_curve_comes_back() {
    let mut eq = Equalizer::default();
    assert!(!eq.view().presets.contains(&CUSTOM.to_owned()));
    assert_eq!(eq.select(CUSTOM), Err(Error::UnknownProfile(CUSTOM.into())));
    eq.set_band(0, 4.0).unwrap();
    eq.save();
    assert!(!eq.view().unsaved);
    eq.select(FLAT).unwrap();
    // Trying something else on a preset doesn't replace what was saved.
    eq.set_band(9, -2.0).unwrap();
    assert!(eq.view().unsaved);
    eq.select(CUSTOM).unwrap();
    assert_eq!(eq.view().gains[0], 4.0);
    assert_eq!(eq.view().gains[9], 0.0);

    let json = serde_json::to_string(eq.settings()).unwrap();
    let again = Equalizer::new(serde_json::from_str(&json).unwrap());
    assert_eq!(again.view(), eq.view());
    assert_eq!(af(&again), af(&eq));
}

#[test]
fn auto_headroom_makes_room_for_boosts() {
    let mut eq = Equalizer::default();
    eq.set_band(1, 6.0).unwrap();
    let v = eq.view();
    assert!(v.applied_preamp_db <= -6.0 && !v.may_distort);
    // A preamp set lower by hand wins; one that is higher doesn't.
    eq.set_preamp(-10.0).unwrap();
    assert_eq!(eq.view().applied_preamp_db, -10.0);
    eq.set_preamp(-1.0).unwrap();
    assert_eq!(eq.view().applied_preamp_db, v.applied_preamp_db);
    eq.set_auto_headroom(false);
    assert_eq!(eq.view().applied_preamp_db, -1.0);
    assert!(eq.view().may_distort);
    eq.set_preamp(-8.0).unwrap();
    assert!(!eq.view().may_distort);
    assert!(eq.set_preamp(1.0).is_err() && eq.set_preamp(f64::NAN).is_err());
}

#[test]
fn the_comparison_is_as_loud_as_the_equalized_sound() {
    let mut eq = Equalizer::default();
    eq.set_bypass(true);
    assert!(!eq.view().bypass, "nothing to compare while off");
    eq.select("Bass boost").unwrap();
    let level = eq.level_db();
    eq.set_bypass(true);
    assert_eq!(eq.level_db(), level);
    let af = af(&eq);
    assert!(af.contains(&format!("g={level:.2}")) && !af.contains("f=62"));
    // Changing anything goes back to the equalized sound.
    eq.set_band(3, 1.0).unwrap();
    assert!(!eq.view().bypass);
}

#[test]
fn each_output_can_have_its_own_curve() {
    let mut eq = Equalizer::default();
    eq.set_output("speaker");
    eq.select("Vocals").unwrap();
    eq.set_output("buds");
    assert_eq!(eq.view().profile, "Vocals", "shared until assigned");
    assert_eq!(eq.assign("car", "Warm"), Err(Error::UnknownOutput));
    eq.assign("buds", "Bass boost").unwrap();
    assert_eq!(eq.view().output_profile.as_deref(), Some("Bass boost"));
    // An edit here stays here.
    eq.set_band(0, 9.0).unwrap();
    eq.set_output("speaker");
    assert_eq!(eq.view().profile, "Vocals");
    assert_eq!(eq.view().output_profile, None);
    eq.set_output("buds");
    assert_eq!(eq.view().gains[0], 9.0);
    // Assigning what plays keeps changes that aren't saved.
    eq.save();
    eq.set_band(0, 7.0).unwrap();
    eq.assign("buds", CUSTOM).unwrap();
    assert_eq!(eq.view().gains[0], 7.0);
    eq.assign("buds", "").unwrap();
    assert_eq!(eq.view().profile, "Vocals");
}

#[test]
fn it_steps_aside_for_a_listening_test() {
    let mut eq = Equalizer::default();
    eq.select("Workout").unwrap();
    let playing = af(&eq);
    eq.hold(true);
    assert_eq!((af(&eq).as_str(), eq.level_db()), ("", 0.0));
    assert!(eq.view().enabled, "still on for the listener");
    eq.hold(false);
    assert_eq!(af(&eq), playing);
}

#[test]
fn damaged_settings_cannot_play_too_loud() {
    let s: Settings = serde_json::from_str(
        r#"{"enabled": true, "auto_headroom": false, "preamp_db": 40.0,
            "shared": {"profile": "Custom", "gains": [90,0,0,0,0,0,0,0,0,-90]}}"#,
    )
    .unwrap();
    let v = Equalizer::new(s).view();
    assert_eq!(v.applied_preamp_db, 0.0);
    assert_eq!((v.gains[0], v.gains[9]), (12.0, -12.0));
}
