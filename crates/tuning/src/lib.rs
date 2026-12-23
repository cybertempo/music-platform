//! Makes one headphone sound like another.
//!
//! - **Measured devices:** [`client`] gets both headphones' published curves from
//!   AutoEq, and [`tune::make_like`] turns the difference into a few filters.
//! - **Unmeasured devices:** [`listen::ListeningTest`] finds a tuning by ear.
//! - [`refs`] suggests which well-regarded headphone a device can get close to.
//! - [`profiles`] remembers a tuning for each output and noise-cancelling mode.
//! - [`service`] puts them together for the app.
//!
//! EQ copies tonal balance. It can't copy soundstage, distortion or isolation, and the
//! UI shouldn't promise it.

pub mod client;
pub mod curve;
pub mod db;
pub mod listen;
pub mod peq;
pub mod profiles;
pub mod refs;
pub mod service;
pub mod tune;

pub use client::{Client, Error};
pub use curve::Curve;
pub use db::{Database, Form, Model};
pub use service::{Host, Output, Service};
pub use tune::{Match, Tuning};

/// The tuning as a stage in the player's filter chain.
pub struct TuningFilter(pub Vec<music_core::FilterSegment>);

impl music_core::AudioFilter for TuningFilter {
    fn id(&self) -> &str {
        "tuning"
    }
    fn order(&self) -> i32 {
        100
    }
    fn enabled(&self) -> bool {
        !self.0.is_empty()
    }
    fn segments(&self, _: &music_core::FilterContext) -> Vec<music_core::FilterSegment> {
        self.0.clone()
    }
}
