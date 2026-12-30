//! The equalizer (`eq` in the UI contract). The work is in `music-equalizer`; this
//! connects it to the engine's player, library and settings.

use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use music_core::{Error as CoreError, Feature};
use music_engine::{Engine, runtime};
use music_equalizer::{Equalizer, EqualizerFilter, Error, View};
use tokio::sync::watch;

use super::dto::BridgeError;
use super::engine::engine;
use crate::frb_generated::StreamSink;

const SETTINGS_KEY: &str = "equalizer";

#[derive(Debug, Clone, Copy)]
pub struct EqPointDto {
    pub hz: f64,
    pub db: f64,
}

#[derive(Debug, Clone)]
pub struct EqDto {
    pub enabled: bool,
    pub profile: String,
    /// The built-in tunings.
    pub presets: Vec<String>,
    /// The listener's own, oldest first.
    pub own: Vec<String>,
    pub gains: Vec<f64>,
    pub preamp_db: f64,
    pub auto_headroom: bool,
    pub bypass: bool,
    /// The current output's own profile; `None` when it uses the shared one.
    pub output_profile: Option<String>,
    pub applied_preamp_db: f64,
    pub may_distort: bool,
    pub unsaved: bool,
    pub response: Vec<EqPointDto>,
}

impl From<View> for EqDto {
    fn from(v: View) -> Self {
        let response = v.response.into_iter();
        Self {
            enabled: v.enabled,
            profile: v.profile,
            presets: v.presets,
            own: v.own,
            gains: v.gains.to_vec(),
            preamp_db: v.preamp_db,
            auto_headroom: v.auto_headroom,
            bypass: v.bypass,
            output_profile: v.output_profile,
            applied_preamp_db: v.applied_preamp_db,
            may_distort: v.may_distort,
            unsaved: v.unsaved,
            response: response.map(|(hz, db)| EqPointDto { hz, db }).collect(),
        }
    }
}

impl From<Error> for BridgeError {
    fn from(e: Error) -> Self {
        let kind = match e {
            Error::UnknownProfile(_) | Error::UnknownOutput => "not_found",
            Error::NoBand(_) | Error::OutOfRange(_) | Error::BadName | Error::NameTaken(_) => {
                "invalid"
            }
        };
        Self {
            kind: kind.into(),
            message: e.to_string(),
            retryable: false,
        }
    }
}

struct Eq {
    engine: Engine,
    state: Mutex<Equalizer>,
    changed: watch::Sender<()>,
}

/// `unsupported` when the feature is off in this build.
fn eq() -> Result<&'static Eq, BridgeError> {
    static E: OnceLock<Eq> = OnceLock::new();
    if let Some(e) = E.get() {
        return Ok(e);
    }
    let engine = engine()?.clone();
    if !engine.has(Feature::Equalizer) {
        return Err(CoreError::unsupported(Feature::Equalizer.id()).into());
    }
    // Unreadable settings must not keep the app from playing: start flat.
    let saved = engine.library().setting(SETTINGS_KEY).unwrap_or_else(|e| {
        tracing::warn!("equalizer settings not read: {e}");
        None
    });
    Ok(E.get_or_init(|| Eq {
        engine,
        state: Mutex::new(Equalizer::new(saved.unwrap_or_default())),
        changed: watch::Sender::new(()),
    }))
}

impl Eq {
    fn lock(&self) -> MutexGuard<'_, Equalizer> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn play(&self, eq: &Equalizer) {
        let filter = Arc::new(EqualizerFilter(eq.segments()));
        if let Err(e) = self.engine.set_filter(filter) {
            tracing::error!("equalizer not applied: {e}");
        }
    }

    /// Changes the equalizer, then saves, plays and announces what follows from it. The
    /// lock is held throughout, so two changes reach the player in order.
    fn change<E>(&self, f: impl FnOnce(&mut Equalizer) -> Result<(), E>) -> Result<(), E> {
        let mut eq = self.lock();
        let (settings, segments, view) = (eq.settings().clone(), eq.segments(), eq.view());
        f(&mut eq)?;
        if *eq.settings() != settings
            && let Err(e) = self
                .engine
                .library()
                .set_setting(SETTINGS_KEY, eq.settings())
        {
            tracing::error!("equalizer not saved: {e}");
        }
        if eq.segments() != segments {
            self.play(&eq);
        }
        if eq.view() != view {
            self.changed.send_replace(());
        }
        Ok(())
    }

    fn update(&self, f: impl FnOnce(&mut Equalizer)) {
        let _ = self.change(|eq| {
            f(eq);
            Ok::<_, std::convert::Infallible>(())
        });
    }
}

/// For the tuning feature: whether its listening test runs, which has to be judged
/// without the equalizer.
pub(crate) fn hold(held: bool) {
    if let Ok(e) = eq() {
        e.update(|eq| eq.hold(held));
    }
}

/// For the loudness warnings: how much louder the equalizer makes the music.
pub(crate) fn level_db() -> f64 {
    eq().map_or(0.0, |e| e.lock().level_db())
}

/// The equalizer now and after every change. A new listener means a new player, so the
/// filters are sent again. Closes at once when the feature is off.
pub fn eq_events(sink: StreamSink<EqDto>) {
    let Ok(e) = eq() else { return };
    let mut rx = e.changed.subscribe();
    e.play(&e.lock());
    runtime::spawn(async move {
        loop {
            let view = e.lock().view();
            if sink.add(view.into()).is_err() || rx.changed().await.is_err() {
                break;
            }
        }
    });
}

/// The shell reports where sound comes out, at start and after every change.
#[flutter_rust_bridge::frb(sync)]
pub fn eq_set_output(id: String) -> Result<(), BridgeError> {
    eq()?.update(|eq| eq.set_output(&id));
    Ok(())
}

#[flutter_rust_bridge::frb(sync)]
pub fn eq_set_enabled(on: bool) -> Result<(), BridgeError> {
    eq()?.update(|eq| eq.set_enabled(on));
    Ok(())
}

#[flutter_rust_bridge::frb(sync)]
pub fn eq_select(name: String) -> Result<(), BridgeError> {
    Ok(eq()?.change(|eq| eq.select(&name))?)
}

#[flutter_rust_bridge::frb(sync)]
pub fn eq_set_band(index: u32, gain_db: f64) -> Result<(), BridgeError> {
    Ok(eq()?.change(|eq| eq.set_band(index as usize, gain_db))?)
}

/// Keeps the changes to the listener's own tuning that plays, or a new one without a
/// chosen name.
#[flutter_rust_bridge::frb(sync)]
pub fn eq_save() -> Result<(), BridgeError> {
    eq()?.update(Equalizer::save);
    Ok(())
}

/// Keeps the current curve as `name`; `replace` allows overwriting one of the listener's
/// own.
#[flutter_rust_bridge::frb(sync)]
pub fn eq_save_as(name: String, replace: bool) -> Result<(), BridgeError> {
    Ok(eq()?.change(|eq| eq.save_as(&name, replace))?)
}

#[flutter_rust_bridge::frb(sync)]
pub fn eq_rename(name: String, to: String) -> Result<(), BridgeError> {
    Ok(eq()?.change(|eq| eq.rename(&name, &to))?)
}

/// The sound stays; it just has no name any more.
#[flutter_rust_bridge::frb(sync)]
pub fn eq_delete(name: String) -> Result<(), BridgeError> {
    Ok(eq()?.change(|eq| eq.delete(&name))?)
}

#[flutter_rust_bridge::frb(sync)]
pub fn eq_set_preamp(db: f64) -> Result<(), BridgeError> {
    Ok(eq()?.change(|eq| eq.set_preamp(db))?)
}

#[flutter_rust_bridge::frb(sync)]
pub fn eq_set_auto_headroom(on: bool) -> Result<(), BridgeError> {
    eq()?.update(|eq| eq.set_auto_headroom(on));
    Ok(())
}

/// Plays the original, as loud as the equalized sound, until called with `false`.
#[flutter_rust_bridge::frb(sync)]
pub fn eq_set_bypass(on: bool) -> Result<(), BridgeError> {
    eq()?.update(|eq| eq.set_bypass(on));
    Ok(())
}

/// Gives an output its own profile; an empty one makes it use the shared one again.
#[flutter_rust_bridge::frb(sync)]
pub fn eq_assign(output_id: String, profile: String) -> Result<(), BridgeError> {
    Ok(eq()?.change(|eq| eq.assign(&output_id, &profile))?)
}
