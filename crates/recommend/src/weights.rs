//! Every number the recommender uses, in one place.

/// Share of familiar songs in a mix, in percent (the listener can change it).
pub const DEFAULT_FAMILIAR_PERCENT: u8 = 69;

/// How much each signal says about liking an artist.
pub const PICKED_ARTIST: f64 = 3.0;
pub const LIKED_SONG: f64 = 1.0;
pub const PLAYED_SONG: f64 = 0.5;
/// A play counts half as much after this many days.
pub const PLAY_HALF_LIFE_DAYS: f64 = 30.0;

/// A song played in the last this many days rests, so the mix doesn't repeat what
/// was just heard.
pub const REST_DAYS: f64 = 2.0;
pub const REST_PENALTY: f64 = 4.0;

/// Later songs in an artist's or playlist's list score slightly lower.
pub const RANK_STEP: f64 = 0.08;
/// Random spread, so each day's mix differs.
pub const JITTER: f64 = 1.5;

/// Most songs by one artist in a mix.
pub const MAX_PER_ARTIST: usize = 3;
