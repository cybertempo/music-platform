//! The one list of features and whether each is part of this build.
//!
//! These switches are for the people building the app: listeners never see them. A
//! feature a listener may choose (lyrics, loudness warnings) also has a normal
//! setting, which only matters while the feature is on here.
//!
//! To add a feature: add a line below, then check it where the feature starts (where
//! its plugin is registered, or at the top of its command). Turning it `off` must
//! leave the rest of the app working; see `docs/features.md`.

use std::collections::BTreeSet;

macro_rules! features {
    ($($(#[$doc:meta])* $name:ident = $id:literal: $state:ident,)+) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum Feature {
            $($(#[$doc])* $name,)+
        }

        impl Feature {
            pub const ALL: &[Feature] = &[$(Feature::$name),+];

            /// Stable name, also used by the Flutter app.
            pub fn id(self) -> &'static str {
                match self { $(Feature::$name => $id),+ }
            }

            /// Whether this build includes the feature.
            pub fn in_build(self) -> bool {
                match self { $(Feature::$name => features!(@$state)),+ }
            }
        }
    };
    (@on) => { true };
    (@off) => { false };
}

features! {
    /// Search and browse YouTube Music. Saved songs from it play without it.
    YoutubeMusic = "youtube_music": on,
    /// Music folders on the device.
    LocalFiles = "local_files": on,
    /// YouTube audio on Android, through NewPipe.
    NewPipe = "newpipe": on,
    /// Leaves a network that YouTube refuses alone for a while, and can use mobile data
    /// instead. The listener has a setting for that, off at first.
    BlockedNetworks = "blocked_networks": on,
    /// YouTube audio on desktop, through yt-dlp.
    YtDlp = "ytdlp": on,
    /// Keeps playing similar songs when the queue runs low.
    Radio = "radio": on,
    /// The listener's own playlists, and online ones kept in the library.
    Playlists = "playlists": on,
    /// Playlists that play one after another behind the queue.
    LinkedPlaylists = "linked_playlists": on,
    /// Stopping the queue after a song, or looping it up to one.
    QueuePoints = "queue_points": on,
    /// Disliking a song: less like it, and never suggested again.
    Dislikes = "dislikes": on,
    /// Rows from online sources on the home page. Recent and liked songs stay.
    HomeSuggestions = "home_suggestions": on,
    /// First-launch questions about languages and artists, editable later.
    TasteSetup = "taste_setup": on,
    /// Home rows picked for the listener from their taste and listening.
    Recommendations = "recommendations": on,
    /// Moment mode: music for the current mood, kept apart from the general taste.
    MomentMode = "moment_mode": on,
    /// Saving songs for offline use. Songs already saved still play.
    Downloads = "downloads": on,
    /// Reopening the app restores the queue and position.
    ResumeQueue = "resume_queue": on,
    /// Lyrics. The listener also has a setting for them.
    Lyrics = "lyrics": on,
    /// Singers, composers and other credits from MusicBrainz.
    SongCredits = "song_credits": on,
    /// Per-device headphone tuning, listening test and hearing check.
    HeadphoneTuning = "headphone_tuning": on,
    /// The equalizer a listener sets by hand.
    Equalizer = "equalizer": on,
    /// Warns when music has been loud for too long.
    LoudnessWarning = "loudness_warning": on,
    /// Gets a song that broke going again by itself. Without it the song stops with an
    /// error, and Play goes on from the same place.
    AutoRecovery = "auto_recovery": on,
    /// Remembers problems on this device, for the Diagnostics page.
    Diagnostics = "diagnostics": on,
    /// Checks GitHub for a newer version.
    AppUpdates = "app_updates": on,
    /// Smaller streams and covers on mobile data. The listener turns it on.
    DataSaver = "data_saver": on,
}

/// Which features are on. [`Features::default`] is what this build ships; tests turn
/// single features off with [`Features::without`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Features(BTreeSet<Feature>);

impl Default for Features {
    fn default() -> Self {
        Feature::ALL
            .iter()
            .copied()
            .filter(|f| f.in_build())
            .collect()
    }
}

impl FromIterator<Feature> for Features {
    fn from_iter<I: IntoIterator<Item = Feature>>(iter: I) -> Self {
        Self(iter.into_iter().collect())
    }
}

impl Features {
    #[must_use]
    pub fn without(mut self, f: Feature) -> Self {
        self.0.remove(&f);
        self
    }
    pub fn has(&self, f: Feature) -> bool {
        self.0.contains(&f)
    }
    pub fn iter(&self) -> impl Iterator<Item = Feature> + '_ {
        self.0.iter().copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_unique() {
        let ids: BTreeSet<_> = Feature::ALL.iter().map(|f| f.id()).collect();
        assert_eq!(ids.len(), Feature::ALL.len());
    }

    #[test]
    fn without_turns_off_only_that_feature() {
        let all = Feature::ALL.iter().copied().collect::<Features>();
        let f = all.clone().without(Feature::Radio);
        assert!(!f.has(Feature::Radio));
        assert_eq!(f.iter().count(), all.iter().count() - 1);
    }
}
