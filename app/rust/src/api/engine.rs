use std::sync::{Arc, Mutex, OnceLock};

use music_core::{DeviceId, Feature, HostEnv, Os, PlayerReport, StreamResolver};
use music_engine::bus::Received;
use music_engine::{
    EndBehaviour, Engine, EntryOrigin, PlayerCommands, Registry, RepeatMode, runtime,
};

use super::commands::{EndBehaviourDto, RepeatDto};

use super::dto::*;
use super::playlists::LinkedPlaylistDto;
use crate::frb_generated::StreamSink;

static ENGINE: OnceLock<Engine> = OnceLock::new();
/// The current Dart listener for player commands. Latest listener wins, so a
/// hot-restarted isolate simply takes over.
static PLAYER_SINK: Mutex<Option<StreamSink<PlayerCommandDto>>> = Mutex::new(None);

pub(crate) fn engine() -> Result<&'static Engine, BridgeError> {
    ENGINE.get().ok_or_else(|| BridgeError {
        kind: "not_started".into(),
        message: "call startEngine first".into(),
        retryable: false,
    })
}

/// Build the plugin registry. A plugin that fails to start is left out with a
/// warning; the app still starts and plays what it can.
fn registry(env: &HostEnv) -> Registry {
    let mut reg = super::diagnostics::begin(env, Registry::new());
    // NewPipe runs in the host app (Android). Off Android nothing attaches to it,
    // so it reports Unsupported and the next resolver is tried.
    if reg.has(Feature::NewPipe) {
        let newpipe = super::host::newpipe_resolver();
        let resolver: Arc<dyn StreamResolver> = if reg.has(Feature::BlockedNetworks) {
            Arc::new(super::blocked::guard(newpipe))
        } else {
            Arc::new(newpipe)
        };
        reg = add(reg, |r| r.with_resolver(resolver));
    }
    // YouTube Music catalogue (search, albums, artists, radio, lyrics). Audio for
    // its tracks comes from the newpipe or ytdlp resolvers.
    if reg.has(Feature::YoutubeMusic) {
        match source_ytmusic::YtMusicSource::new(env.cache_dir.join("rustypipe")) {
            Ok(s) => reg = add(reg, |r| r.with_source(Arc::new(s))),
            Err(e) => tracing::warn!("YouTube Music unavailable: {e}"),
        }
    }
    reg
}

/// Applies one registration; on failure keeps the registry as it was.
fn add(reg: Registry, f: impl FnOnce(Registry) -> music_core::Result<Registry>) -> Registry {
    match f(reg.clone()) {
        Ok(r) => r,
        Err(e) => {
            // Only a duplicate ID fails, which is a programming error.
            tracing::error!("plugin registration failed: {e}");
            reg
        }
    }
}

#[flutter_rust_bridge::frb(sync)]
pub fn engine_version() -> String {
    env!("CARGO_PKG_VERSION").to_owned()
}

/// IDs of the features in this build, for the parts the Flutter app starts itself.
#[flutter_rust_bridge::frb(sync)]
pub fn enabled_features() -> Result<Vec<String>, BridgeError> {
    let features = engine()?.registry().features();
    Ok(features.iter().map(|f| f.id().to_owned()).collect())
}

/// Idempotent: a second call (e.g. after a Dart hot restart) is a no-op.
#[flutter_rust_bridge::frb(sync)]
pub fn start_engine(config: EngineConfig) -> Result<(), BridgeError> {
    if ENGINE.get().is_some() {
        return Ok(());
    }
    crate::crash::record_panics(std::path::PathBuf::from(&config.data_dir));
    let env = HostEnv {
        os: match config.os {
            OsDto::Android => Os::Android,
            OsDto::MacOs => Os::MacOs,
            OsDto::Linux => Os::Linux,
            OsDto::Windows => Os::Windows,
        },
        device_id: DeviceId(config.device_id),
        device_name: config.device_name,
        data_dir: config.data_dir.into(),
        cache_dir: config.cache_dir.into(),
        music_root: config.music_root.into(),
        library_dirs: config.library_dirs.into_iter().map(Into::into).collect(),
    };
    // The engine spawns onto its own runtime, so enter it while constructing.
    let _guard = runtime::handle().enter();
    // Local folders, local files and (desktop) yt-dlp: see crate::plugins.
    let (reg, local) = crate::plugins::registry(&env, registry(&env));
    let config_dirs = super::local::Dirs::of(&env);
    let (engine, cmds) = Engine::new(env, reg);
    super::blocked::restore(&engine);
    if ENGINE.set(engine).is_ok() {
        forward_player_commands(cmds);
        if let Some(local) = local {
            super::local::start(&config_dirs, local);
        }
    }
    Ok(())
}

fn forward_player_commands(mut cmds: PlayerCommands) {
    runtime::spawn(async move {
        while let Some(cmd) = cmds.0.recv().await {
            let mut slot = PLAYER_SINK.lock().unwrap_or_else(|e| e.into_inner());
            let delivered = slot.as_ref().is_some_and(|s| s.add(cmd.into()).is_ok());
            if !delivered {
                // No listener, or it went away: drop the command. The engine's
                // state stays authoritative and the next Load resyncs the player.
                *slot = None;
            }
        }
    });
}

/// Commands for the Dart player. Infallible on purpose: errors from FRB stream
/// registration surface as uncaught async errors in Dart. A new call replaces
/// the previous listener.
pub fn player_commands(sink: StreamSink<PlayerCommandDto>) {
    *PLAYER_SINK.lock().unwrap_or_else(|e| e.into_inner()) = Some(sink);
    if let Ok(engine) = engine() {
        engine.player_replaced();
    }
}

/// Engine events for the UI. If the engine isn't started the stream just closes.
pub fn engine_events(sink: StreamSink<EngineEventDto>) {
    let Ok(engine) = engine() else { return };
    let mut sub = engine.subscribe();
    runtime::spawn(async move {
        loop {
            let dto = match sub.recv().await {
                Received::Event(e) => e.into(),
                Received::Lagged { missed } => EngineEventDto::Lagged { missed },
                Received::Closed => break,
            };
            if sink.add(dto).is_err() {
                break;
            }
        }
    });
}

/// `load` is the number of the Load the event is about (0: none), and `seq` counts the
/// reports: these calls run side by side, so they can overtake each other.
pub async fn report_player_event(
    load: u32,
    seq: u32,
    event: PlayerEventDto,
) -> Result<(), BridgeError> {
    let engine = engine()?.clone();
    let report = PlayerReport {
        load,
        seq,
        event: event.into(),
    };
    runtime::spawn(async move { engine.on_player_report(report).await })
        .await
        .map_err(|e| BridgeError {
            kind: "internal".into(),
            message: e.to_string(),
            retryable: false,
        })?
        .map_err(Into::into)
}

/// Where the current song is, or where Play will start it, in milliseconds.
#[flutter_rust_bridge::frb(sync)]
pub fn playback_position() -> Result<u64, BridgeError> {
    Ok(engine()?.playback_position_ms())
}

/// Keeps the queue and the place in the song, in case the app is closed now.
#[flutter_rust_bridge::frb(sync)]
pub fn save_session() -> Result<(), BridgeError> {
    engine()?.save_session();
    Ok(())
}

#[flutter_rust_bridge::frb(sync)]
pub fn queue_snapshot() -> Result<QueueDto, BridgeError> {
    let s = engine()?.queue_snapshot();
    Ok(QueueDto {
        revision: s.revision,
        current: s.current.map(|c| c.0),
        shuffled: s.shuffled,
        repeat: match s.repeat {
            RepeatMode::Off => RepeatDto::Off,
            RepeatMode::One => RepeatDto::One,
            RepeatMode::All => RepeatDto::All,
            RepeatMode::Count(n) => RepeatDto::Count(n),
        },
        end: match &s.end {
            EndBehaviour::Stop => EndBehaviourDto::Stop,
            EndBehaviour::Radio => EndBehaviourDto::Radio,
            EndBehaviour::Fallback(p) => EndBehaviourDto::Fallback(p.to_string()),
        },
        temporary: s.temporary,
        point: s.point.map(Into::into),
        linked: s
            .linked
            .iter()
            .map(|l| LinkedPlaylistDto::new(l.id, &l.playlist))
            .collect(),
        entries: s
            .entries
            .iter()
            .map(|e| QueueEntryDto {
                entry_id: e.id.0,
                track: (&e.track).into(),
                origin: match e.origin {
                    EntryOrigin::Manual => EntryOriginDto::Manual,
                    EntryOrigin::Radio => EntryOriginDto::Radio,
                    EntryOrigin::Linked => EntryOriginDto::Linked,
                    EntryOrigin::Fallback => EntryOriginDto::Fallback,
                },
                pinned: e.pinned,
            })
            .collect(),
    })
}

#[flutter_rust_bridge::frb(init)]
pub fn init_app() {
    flutter_rust_bridge::setup_default_user_utils();
}
