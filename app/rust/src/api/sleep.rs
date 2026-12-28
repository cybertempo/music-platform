//! The sleep timer.

use std::time::Duration;

use music_engine::{SleepAfter, SleepTimer, SleepView, runtime};

use super::dto::BridgeError;
use super::engine::engine;
use crate::frb_generated::StreamSink;

#[derive(Debug, Clone, Copy)]
pub enum SleepAfterDto {
    Minutes(u32),
    EndOfSong,
    Songs(u32),
}

#[derive(Debug, Clone)]
pub struct SleepTimerDto {
    pub after: SleepAfterDto,
    pub fade_out: bool,
}

#[derive(Debug, Clone)]
pub struct SleepViewDto {
    /// `None` when no timer is on.
    pub timer: Option<SleepTimerDto>,
    pub ends_at_unix_ms: Option<u64>,
    pub songs_left: Option<u32>,
    /// How many timers have run out since the app started.
    pub ended: u32,
}

impl From<SleepView> for SleepViewDto {
    fn from(v: SleepView) -> Self {
        Self {
            timer: v.timer.map(|t| SleepTimerDto {
                after: match t.after {
                    SleepAfter::Time(d) => SleepAfterDto::Minutes((d.as_secs() / 60) as u32),
                    SleepAfter::EndOfSong => SleepAfterDto::EndOfSong,
                    SleepAfter::Songs(n) => SleepAfterDto::Songs(n),
                },
                fade_out: t.fade_out,
            }),
            ends_at_unix_ms: v.ends_at_unix_ms,
            songs_left: v.songs_left,
            ended: v.ended,
        }
    }
}

/// Turns the timer on, replaces it, or with `None` turns it off.
#[flutter_rust_bridge::frb(sync)]
pub fn set_sleep_timer(timer: Option<SleepTimerDto>) -> Result<(), BridgeError> {
    let timer = timer.map(|t| SleepTimer {
        after: match t.after {
            SleepAfterDto::Minutes(m) => SleepAfter::Time(Duration::from_secs(u64::from(m) * 60)),
            SleepAfterDto::EndOfSong => SleepAfter::EndOfSong,
            SleepAfterDto::Songs(n) => SleepAfter::Songs(n),
        },
        fade_out: t.fade_out,
    });
    Ok(engine()?.set_sleep_timer(timer)?)
}

/// The timer now and after every change. If the engine isn't started the stream closes.
pub fn sleep_timer_events(sink: StreamSink<SleepViewDto>) {
    let Ok(engine) = engine() else { return };
    let mut rx = engine.sleep_timer();
    runtime::spawn(async move {
        loop {
            let view = *rx.borrow_and_update();
            if sink.add(view.into()).is_err() || rx.changed().await.is_err() {
                break;
            }
        }
    });
}
