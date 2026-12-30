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

fn reopened(eq: &Equalizer) -> Equalizer {
    let json = serde_json::to_string(eq.settings()).unwrap();
    Equalizer::new(serde_json::from_str(&json).unwrap())
}

#[test]
fn several_tunings_can_be_kept() {
    let mut eq = Equalizer::default();
    assert_eq!(eq.select("Gym"), Err(Error::UnknownProfile("Gym".into())));
    eq.set_band(0, 4.0).unwrap();
    eq.save_as("  Gym ", false).unwrap();
    assert!(!eq.view().unsaved);
    eq.select("Rock").unwrap();
    eq.set_band(9, -2.0).unwrap();
    assert_eq!(eq.view().profile, CUSTOM, "built-in ones aren't changed");
    eq.save_as("Night drive", false).unwrap();
    assert_eq!(eq.view().own, ["Gym", "Night drive"]);
    eq.select("Gym").unwrap();
    assert_eq!((eq.view().gains[0], eq.view().gains[9]), (4.0, 0.0));

    let again = reopened(&eq);
    assert_eq!(again.view(), eq.view());
    assert_eq!(af(&again), af(&eq));
}

#[test]
fn an_edited_tuning_keeps_its_name_until_saved_or_dropped() {
    let mut eq = Equalizer::default();
    eq.set_band(0, 4.0).unwrap();
    eq.save_as("Gym", false).unwrap();
    eq.set_band(0, 6.0).unwrap();
    assert!(eq.view().unsaved && eq.view().profile == "Gym");
    assert!(reopened(&eq).view().unsaved, "changes outlive a restart");
    // Choosing it again drops the changes.
    eq.select("Gym").unwrap();
    assert!(eq.view().gains[0] == 4.0 && !eq.view().unsaved);
    eq.set_band(0, 6.0).unwrap();
    eq.save();
    eq.select(FLAT).unwrap();
    eq.select("Gym").unwrap();
    assert_eq!(eq.view().gains[0], 6.0);
    assert_eq!(eq.view().own, ["Gym"]);
}

#[test]
fn names_are_checked() {
    let mut eq = Equalizer::default();
    eq.set_band(0, 4.0).unwrap();
    for bad in ["", "  ", "a\u{7}b", &"x".repeat(41)] {
        assert_eq!(eq.save_as(bad, true), Err(Error::BadName), "{bad:?}");
    }
    for taken in ["rock", CUSTOM, FLAT] {
        let e = Err(Error::NameTaken(taken.into()));
        assert_eq!(eq.save_as(taken, true), e, "even when asked to replace");
    }
    eq.save_as("Gym", false).unwrap();
    eq.set_band(0, 5.0).unwrap();
    assert!(eq.save_as("gym", false).is_err());
    eq.save_as("gym", true).unwrap();
    assert_eq!(eq.view().own, ["Gym"]);
    // Kept without a name.
    for want in ["My tuning", "My tuning 2"] {
        eq.select(FLAT).unwrap();
        eq.set_band(1, 1.0).unwrap();
        eq.save();
        assert_eq!(eq.view().profile, want);
    }
}

#[test]
fn renaming_and_deleting_dont_change_the_sound() {
    let mut eq = Equalizer::default();
    eq.set_output("buds");
    eq.set_band(0, 4.0).unwrap();
    eq.save_as("Gym", false).unwrap();
    eq.assign("buds", "Gym").unwrap();
    let playing = af(&eq);
    assert!(eq.rename("Rock", "Mine").is_err() && eq.rename("Gym", "Jazz").is_err());
    eq.rename("Gym", "GYM").unwrap();
    eq.rename("GYM", "Run").unwrap();
    assert_eq!(eq.view().output_profile.as_deref(), Some("Run"));
    assert_eq!(eq.view().own, ["Run"]);
    assert!(!eq.view().unsaved);

    assert!(eq.delete("Rock").is_err());
    eq.delete("Run").unwrap();
    let v = eq.view();
    assert!(v.own.is_empty() && v.unsaved && v.profile == CUSTOM);
    assert_eq!(af(&eq), playing);
    // So a mistake can be undone by saving it again.
    eq.save_as("Run", false).unwrap();
    assert_eq!(af(&eq), playing);
    eq.set_output("speaker");
    assert_eq!(eq.view().profile, CUSTOM, "also where it isn't playing");
}

#[test]
fn a_saved_change_reaches_every_output_using_the_tuning() {
    let mut eq = Equalizer::default();
    eq.set_output("buds");
    eq.set_band(0, 4.0).unwrap();
    eq.save_as("Gym", false).unwrap();
    eq.assign("buds", "Gym").unwrap();
    eq.set_band(0, 6.0).unwrap();
    eq.set_output("speaker");
    assert_eq!(eq.view().gains[0], 4.0, "not before it is saved");
    eq.set_output("buds");
    eq.save();
    eq.set_output("speaker");
    assert!(eq.view().gains[0] == 6.0 && !eq.view().unsaved);
}

#[test]
fn the_one_curve_of_the_first_version_is_kept() {
    let old = r#"{"enabled": true, "auto_headroom": true, "preamp_db": 0.0,
        "shared": {"profile": "Custom", "gains": [3,0,0,0,0,0,0,0,0,0]},
        "outputs": {"buds": {"profile": "Custom", "gains": [9,0,0,0,0,0,0,0,0,0]}},
        "saved": [3,0,0,0,0,0,0,0,0,0]}"#;
    let mut eq = Equalizer::new(serde_json::from_str(old).unwrap());
    let v = eq.view();
    assert_eq!((v.profile.as_str(), v.unsaved), ("My tuning", false));
    assert_eq!(reopened(&eq).view(), v, "once only");
    eq.set_output("buds");
    let v = eq.view();
    assert!(v.profile == CUSTOM && v.unsaved && v.gains[0] == 9.0);
}

#[test]
fn every_built_in_tuning_plays_without_distorting() {
    let mut eq = Equalizer::default();
    let names = eq.view().presets;
    assert!(names.iter().any(|n| n == "Rock") && names.iter().any(|n| n == "Pop"));
    for name in &names {
        eq.select(name).unwrap();
        let v = eq.view();
        assert!(!v.may_distort && !v.unsaved, "{name}");
        // Turned down enough even if only the highest band played.
        let top = v.gains.iter().copied().fold(0.0, f64::max);
        assert!(v.applied_preamp_db <= -top, "{name}");
    }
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
    eq.assign("buds", "My tuning").unwrap();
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
