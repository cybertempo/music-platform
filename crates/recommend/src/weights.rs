//! Every number the recommender uses, in one place.

/// Share of familiar songs in a mix, in percent (the listener can change it).
pub const DEFAULT_FAMILIAR_PERCENT: u8 = 69;

/// How much each signal says about liking an artist.
pub const PICKED_ARTIST: f64 = 3.0;
pub const LIKED_SONG: f64 = 1.0;
pub const PLAYED_SONG: f64 = 0.5;
/// How much a dislike says against its artists.
pub const DISLIKED_SONG: f64 = 1.0;
/// A disliked song isn't suggested for this many days, and after that only one day in so
/// many.
pub const DISLIKED_REST_DAYS: u64 = 7;
pub const DISLIKED_ONE_DAY_IN: u64 = 5;
/// In radio, one in so many songs is left out if its artists are disliked more than liked.
pub const DISLIKED_ARTIST_SKIP: u64 = 2;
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

/// A playlist's title for a moment: naming one thing that was asked for, and naming
/// another mood, style or decade instead.
pub const MOMENT_FACET: f64 = 1.0;
/// Naming a word no list knows (an artist, "Christmas"), which is the most specific.
pub const MOMENT_EXTRA: f64 = 2.0;
pub const MOMENT_CLASH: f64 = 2.0;
/// Languages from the setup used when a description names none.
pub const MOMENT_OWN_LANGUAGES: usize = 3;
/// Most playlist searches for one description.
pub const MOMENT_SEARCHES: usize = 8;
/// How slowly a song's place in a "similar songs" list matters less. High: being in
/// several lists counts for more than being on top of one.
pub const SIMILAR_RANK: f64 = 60.0;

/// Most songs by one artist in a mix.
pub const MAX_PER_ARTIST: usize = 3;
