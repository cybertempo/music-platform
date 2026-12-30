//! The listener's playlists, playlists linked behind the queue, a queue song's menu, and
//! dislikes.

use music_core::{Error, Feature, Playlist, PlaylistId, QueueEntryId};
use music_engine::{Engine, LibraryPlaylistView, PlaylistGroup, QueueGroup, QueuePoint};

use super::commands::{art, invalid, on_engine, track_id, track_ids};
use super::dto::{BridgeError, TrackDto};
use super::engine::engine;

/// Where the queue stops or loops. Nothing is taken out of it.
#[derive(Debug, Clone, Copy)]
pub enum QueuePointDto {
    /// The music stops after this entry.
    StopAfter(u64),
    /// The queue starts again from its first song after this entry.
    LoopTo(u64),
    /// The music stops after this group.
    StopAfterGroup(u64),
    /// This group plays over and over.
    LoopGroup(u64),
}

impl From<QueuePoint> for QueuePointDto {
    fn from(p: QueuePoint) -> Self {
        match p {
            QueuePoint::StopAfter(e) => Self::StopAfter(e.0),
            QueuePoint::LoopTo(e) => Self::LoopTo(e.0),
            QueuePoint::StopAfterGroup(g) => Self::StopAfterGroup(g),
            QueuePoint::LoopGroup(g) => Self::LoopGroup(g),
        }
    }
}

/// Songs that stay together in the queue.
#[derive(Debug, Clone)]
pub struct QueueGroupDto {
    pub group_id: u64,
    pub name: Option<String>,
    pub entries: Vec<u64>,
}

impl From<QueueGroup> for QueueGroupDto {
    fn from(g: QueueGroup) -> Self {
        Self {
            group_id: g.id,
            name: g.name,
            entries: g.entries.into_iter().map(|e| e.0).collect(),
        }
    }
}

/// A playlist that plays once the queue runs out of the listener's songs.
#[derive(Debug, Clone)]
pub struct LinkedPlaylistDto {
    pub link_id: u64,
    pub playlist_id: String,
    pub title: String,
    pub track_count: Option<u32>,
    pub artwork_url: Option<String>,
}

impl LinkedPlaylistDto {
    pub(crate) fn new(link_id: u64, p: &Playlist) -> Self {
        Self {
            link_id,
            playlist_id: p.id.to_string(),
            title: p.title.clone(),
            track_count: p.track_count,
            artwork_url: art(&p.artwork),
        }
    }
}

#[derive(Debug, Clone)]
pub struct LibraryEntryDto {
    /// `None` in an online playlist, which can't be edited.
    pub entry_id: Option<i64>,
    pub track: TrackDto,
}

/// Songs that stay together in a playlist, in order.
#[derive(Debug, Clone)]
pub struct PlaylistGroupDto {
    pub group_id: u64,
    pub name: Option<String>,
    pub entries: Vec<i64>,
}

impl From<PlaylistGroup> for PlaylistGroupDto {
    fn from(g: PlaylistGroup) -> Self {
        Self {
            group_id: g.id,
            name: g.name,
            entries: g.entries.into_iter().map(|e| e.0).collect(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct LibraryPlaylistDto {
    pub id: String,
    pub title: String,
    pub description: String,
    pub owner: Option<String>,
    pub artwork_url: Option<String>,
    /// Made in this app, so it can be edited.
    pub own: bool,
    pub revision: u64,
    pub entries: Vec<LibraryEntryDto>,
    pub groups: Vec<PlaylistGroupDto>,
}

impl From<LibraryPlaylistView> for LibraryPlaylistDto {
    fn from(v: LibraryPlaylistView) -> Self {
        Self {
            id: v.playlist.id.to_string(),
            title: v.playlist.title,
            description: v.playlist.description.unwrap_or_default(),
            owner: v.playlist.owner,
            artwork_url: art(&v.playlist.artwork),
            own: v.own,
            revision: v.revision,
            groups: v.groups.into_iter().map(Into::into).collect(),
            entries: v
                .entries
                .iter()
                .map(|e| LibraryEntryDto {
                    entry_id: e.id.map(|i| i.0),
                    track: (&e.track).into(),
                })
                .collect(),
        }
    }
}

fn playlist_id(id: &str) -> Result<PlaylistId, BridgeError> {
    id.parse()
        .map_err(|_| invalid(format!("not a playlist id: {id}")))
}

// ---- the library's playlists ------------------------------------------------------------

/// The listener's own playlists, then the online ones they keep.
pub async fn library_playlists() -> Result<Vec<LibraryPlaylistDto>, BridgeError> {
    let all = on_engine(|e| async move { e.library_playlists() }).await?;
    Ok(all.into_iter().map(Into::into).collect())
}

/// Makes a playlist, with songs in it if there are any. Returns its ID.
pub async fn create_playlist(name: String, track_ids: Vec<String>) -> Result<String, BridgeError> {
    let ids = self::track_ids(&track_ids)?;
    on_engine(move |e| async move { e.create_playlist(&name, &ids).await })
        .await
        .map(|id| id.to_string())
}

#[flutter_rust_bridge::frb(sync)]
pub fn rename_playlist(id: String, name: String) -> Result<(), BridgeError> {
    let id = playlist_id(&id)?;
    Ok(engine()?.playlist_library()?.rename_playlist(&id, &name)?)
}

#[flutter_rust_bridge::frb(sync)]
pub fn set_playlist_description(id: String, text: String) -> Result<(), BridgeError> {
    let id = playlist_id(&id)?;
    let e = engine()?;
    Ok(e.playlist_library()?.set_playlist_description(&id, &text)?)
}

/// Can be undone for 30 days with [`undo_delete_playlist`].
#[flutter_rust_bridge::frb(sync)]
pub fn delete_playlist(id: String) -> Result<(), BridgeError> {
    let id = playlist_id(&id)?;
    Ok(engine()?.playlist_library()?.delete_playlist(&id)?)
}

#[flutter_rust_bridge::frb(sync)]
pub fn undo_delete_playlist(id: String) -> Result<(), BridgeError> {
    let id = playlist_id(&id)?;
    Ok(engine()?.playlist_library()?.undo_delete_playlist(&id)?)
}

pub async fn add_to_playlist(
    id: String,
    track_ids: Vec<String>,
    expected_revision: u64,
) -> Result<(), BridgeError> {
    let id = playlist_id(&id)?;
    let ids = self::track_ids(&track_ids)?;
    on_engine(move |e| async move {
        e.add_to_playlist(&id, &ids, expected_revision)
            .await
            .map(|_| ())
    })
    .await
}

#[flutter_rust_bridge::frb(sync)]
pub fn remove_from_playlist(
    id: String,
    entry_ids: Vec<i64>,
    expected_revision: u64,
) -> Result<(), BridgeError> {
    let id = playlist_id(&id)?;
    let ids = song_ids(entry_ids);
    Ok(engine()?.edit_playlist(&id, expected_revision, |p| p.remove_entries(None, &ids))?)
}

#[flutter_rust_bridge::frb(sync)]
pub fn move_playlist_entry(
    id: String,
    entry_id: i64,
    to: u32,
    expected_revision: u64,
) -> Result<(), BridgeError> {
    let id = playlist_id(&id)?;
    let ids = song_ids(vec![entry_id]);
    let to = to as usize;
    Ok(engine()?.edit_playlist(&id, expected_revision, |p| p.move_entries(None, &ids, to))?)
}

/// Moves songs next to each other, in the order given.
#[flutter_rust_bridge::frb(sync)]
pub fn move_playlist_entries(
    id: String,
    entry_ids: Vec<i64>,
    to: u32,
    expected_revision: u64,
) -> Result<(), BridgeError> {
    let id = playlist_id(&id)?;
    let ids = song_ids(entry_ids);
    let to = to as usize;
    let e = with_switch(Feature::QueueSelection, "moving several songs")?;
    Ok(e.edit_playlist(&id, expected_revision, |p| p.move_entries(None, &ids, to))?)
}

/// Mixes these songs and leaves the others where they are.
#[flutter_rust_bridge::frb(sync)]
pub fn shuffle_playlist_entries(
    id: String,
    entry_ids: Vec<i64>,
    expected_revision: u64,
) -> Result<(), BridgeError> {
    let id = playlist_id(&id)?;
    let ids = song_ids(entry_ids);
    let e = with_switch(Feature::QueueSelection, "shuffling some songs")?;
    let seed = super::commands::seed();
    Ok(e.edit_playlist(&id, expected_revision, |p| {
        p.shuffle_entries(None, &ids, seed)
    })?)
}

/// Returns the group's ID.
#[flutter_rust_bridge::frb(sync)]
pub fn group_playlist_entries(
    id: String,
    entry_ids: Vec<i64>,
    expected_revision: u64,
) -> Result<u64, BridgeError> {
    let id = playlist_id(&id)?;
    let ids = song_ids(entry_ids);
    let e = with_switch(Feature::QueueGroups, "groups in a playlist")?;
    Ok(e.edit_playlist(&id, expected_revision, |p| p.group_entries(None, &ids))?)
}

/// Ends a group, or takes only some songs out of it.
#[flutter_rust_bridge::frb(sync)]
pub fn ungroup_playlist_entries(
    id: String,
    group_id: u64,
    entry_ids: Option<Vec<i64>>,
    expected_revision: u64,
) -> Result<(), BridgeError> {
    let id = playlist_id(&id)?;
    let ids = entry_ids.map(song_ids);
    Ok(engine()?.edit_playlist(&id, expected_revision, |p| {
        p.ungroup(None, group_id, ids.as_deref())
    })?)
}

/// An empty name takes it away.
#[flutter_rust_bridge::frb(sync)]
pub fn rename_playlist_group(
    id: String,
    group_id: u64,
    name: String,
    expected_revision: u64,
) -> Result<(), BridgeError> {
    let id = playlist_id(&id)?;
    Ok(engine()?.edit_playlist(&id, expected_revision, |p| {
        p.rename_group(None, group_id, &name)
    })?)
}

/// Takes back the last move, removal, shuffle, grouping or ungrouping in this playlist.
#[flutter_rust_bridge::frb(sync)]
pub fn undo_playlist_edit(id: String, expected_revision: u64) -> Result<(), BridgeError> {
    let id = playlist_id(&id)?;
    Ok(engine()?.edit_playlist(&id, expected_revision, |p| p.undo_edit(None))?)
}

/// A playlist's entries, for the queue planner that edits it.
fn song_ids(ids: Vec<i64>) -> Vec<QueueEntryId> {
    ids.into_iter()
        .map(|e| QueueEntryId(u64::try_from(e).unwrap_or_default()))
        .collect()
}

/// Copies any playlist, online ones too, into one that can be edited. Returns its ID.
pub async fn duplicate_playlist(id: String) -> Result<String, BridgeError> {
    let id = playlist_id(&id)?;
    on_engine(move |e| async move { e.duplicate_playlist(&id).await })
        .await
        .map(|id| id.to_string())
}

/// Keeps an online playlist in the library.
pub async fn follow_playlist(id: String) -> Result<(), BridgeError> {
    let id = playlist_id(&id)?;
    on_engine(move |e| async move { e.follow_playlist(&id).await }).await
}

#[flutter_rust_bridge::frb(sync)]
pub fn unfollow_playlist(id: String) -> Result<(), BridgeError> {
    let id = playlist_id(&id)?;
    Ok(engine()?.playlist_library()?.unfollow_playlist(&id)?)
}

// ---- linked to the queue ----------------------------------------------------------------

/// Returns the new link's ID.
pub async fn link_playlist(id: String) -> Result<u64, BridgeError> {
    let id = playlist_id(&id)?;
    on_engine(move |e| async move { e.link_playlist(&id).await }).await
}

#[flutter_rust_bridge::frb(sync)]
pub fn unlink_playlist(link_id: u64, expected_revision: u64) -> Result<(), BridgeError> {
    Ok(engine()?.edit_queue(|q| q.unlink_playlist(Some(expected_revision), link_id))?)
}

#[flutter_rust_bridge::frb(sync)]
pub fn move_linked_playlist(
    link_id: u64,
    to: u32,
    expected_revision: u64,
) -> Result<(), BridgeError> {
    let to = to as usize;
    Ok(engine()?.edit_queue(|q| q.move_linked_playlist(Some(expected_revision), link_id, to))?)
}

// ---- a queue song's menu ----------------------------------------------------------------

/// Adds songs right after an entry.
pub async fn queue_insert_after(
    entry_id: u64,
    track_ids: Vec<String>,
    expected_revision: u64,
) -> Result<(), BridgeError> {
    let ids = self::track_ids(&track_ids)?;
    on_engine(move |e| async move {
        let mut tracks = Vec::with_capacity(ids.len());
        for id in &ids {
            tracks.push(e.track(id).await?);
        }
        e.edit_queue(|q| q.insert_after(Some(expected_revision), QueueEntryId(entry_id), tracks))
            .map(|_| ())
    })
    .await
}

/// Adds a whole playlist, or an album, after an entry or (with `None`) after what the
/// listener queued. It takes no revision: the songs may take a while to load, and the
/// entry says where they go however the queue changed meanwhile.
pub async fn queue_add_collection(
    id: String,
    is_album: bool,
    after: Option<u64>,
) -> Result<(), BridgeError> {
    let bad = |_| invalid(format!("not an album or playlist id: {id}"));
    let (album, playlist) = if is_album {
        (Some(id.parse().map_err(bad)?), None)
    } else {
        (None, Some(playlist_id(&id)?))
    };
    let own = playlist.clone();
    on_engine(move |e| async move {
        let tracks = match (album, playlist) {
            (Some(a), _) => e.album(&a).await?.tracks.items,
            (_, Some(p)) => e.playlist(&p).await?.tracks,
            _ => vec![],
        };
        if tracks.is_empty() {
            return Err(Error::not_found("songs to add"));
        }
        let groups = own.map(|p| e.group_songs(&p)).unwrap_or_default();
        e.edit_queue(|q| {
            let ids = match after {
                Some(entry) => q.insert_after(None, QueueEntryId(entry), tracks)?,
                None => q.add_to_queue(None, tracks)?,
            };
            q.adopt_groups(Some(&ids), &groups);
            Ok(())
        })
    })
    .await
}

/// After playing a playlist: its groups are in the queue too.
#[flutter_rust_bridge::frb(sync)]
pub fn queue_group_like_playlist(id: String) -> Result<(), BridgeError> {
    Ok(engine()?.group_like_playlist(&playlist_id(&id)?)?)
}

/// Stops or loops the queue at an entry; `None` plays on as usual.
#[flutter_rust_bridge::frb(sync)]
pub fn queue_set_point(
    point: Option<QueuePointDto>,
    expected_revision: u64,
) -> Result<(), BridgeError> {
    let e = engine()?;
    if !e.registry().has(Feature::QueuePoints) {
        return Err(Error::unsupported("stopping or looping at a song").into());
    }
    let point = point.map(|p| match p {
        QueuePointDto::StopAfter(id) => QueuePoint::StopAfter(QueueEntryId(id)),
        QueuePointDto::LoopTo(id) => QueuePoint::LoopTo(QueueEntryId(id)),
        QueuePointDto::StopAfterGroup(id) => QueuePoint::StopAfterGroup(id),
        QueuePointDto::LoopGroup(id) => QueuePoint::LoopGroup(id),
    });
    Ok(e.edit_queue(|q| q.set_point(Some(expected_revision), point))?)
}

// ---- several songs of the queue ----------------------------------------------------------

/// The engine, if this build has the feature.
fn with_switch(f: Feature, what: &str) -> Result<&'static Engine, BridgeError> {
    let e = engine()?;
    if e.registry().has(f) {
        Ok(e)
    } else {
        Err(Error::unsupported(what).into())
    }
}

fn entry_ids(ids: Vec<u64>) -> Vec<QueueEntryId> {
    ids.into_iter().map(QueueEntryId).collect()
}

/// Moves songs next to each other, in the order given.
#[flutter_rust_bridge::frb(sync)]
pub fn queue_move_entries(
    entries: Vec<u64>,
    to: u32,
    expected_revision: u64,
) -> Result<(), BridgeError> {
    let e = with_switch(Feature::QueueSelection, "moving several songs")?;
    let ids = entry_ids(entries);
    Ok(e.edit_queue(|q| q.move_entries(Some(expected_revision), &ids, to as usize))?)
}

#[flutter_rust_bridge::frb(sync)]
pub fn queue_remove_entries(entries: Vec<u64>, expected_revision: u64) -> Result<(), BridgeError> {
    let e = with_switch(Feature::QueueSelection, "removing several songs")?;
    let ids = entry_ids(entries);
    Ok(e.edit_queue(|q| q.remove_entries(Some(expected_revision), &ids))?)
}

/// Takes back the last move, removal, grouping or ungrouping.
#[flutter_rust_bridge::frb(sync)]
pub fn queue_undo_edit(expected_revision: u64) -> Result<(), BridgeError> {
    Ok(engine()?.edit_queue(|q| q.undo_edit(Some(expected_revision)))?)
}

/// Mixes those of these songs that are still to come.
#[flutter_rust_bridge::frb(sync)]
pub fn queue_shuffle_entries(entries: Vec<u64>, expected_revision: u64) -> Result<(), BridgeError> {
    let e = with_switch(Feature::QueueSelection, "shuffling some songs")?;
    let ids = entry_ids(entries);
    let seed = super::commands::seed();
    Ok(e.edit_queue(|q| q.shuffle_entries(Some(expected_revision), &ids, seed))?)
}

/// What the queue does at a new group.
#[derive(Debug, Clone, Copy)]
pub enum GroupPointDto {
    None,
    StopAfter,
    Loop,
}

/// Returns the group's ID.
#[flutter_rust_bridge::frb(sync)]
pub fn queue_group(
    entries: Vec<u64>,
    point: GroupPointDto,
    expected_revision: u64,
) -> Result<u64, BridgeError> {
    let e = with_switch(Feature::QueueGroups, "groups in the queue")?;
    let point: Option<fn(u64) -> QueuePoint> = match point {
        GroupPointDto::None => None,
        GroupPointDto::StopAfter => Some(QueuePoint::StopAfterGroup),
        GroupPointDto::Loop => Some(QueuePoint::LoopGroup),
    };
    if point.is_some() {
        with_switch(Feature::QueuePoints, "stopping or looping at a group")?;
    }
    let ids = entry_ids(entries);
    Ok(e.edit_queue(|q| {
        let g = q.group_entries(Some(expected_revision), &ids)?;
        if let Some(p) = point {
            q.set_point(None, Some(p(g)))?;
        }
        Ok(g)
    })?)
}

/// An empty name takes it away.
#[flutter_rust_bridge::frb(sync)]
pub fn queue_rename_group(
    group_id: u64,
    name: String,
    expected_revision: u64,
) -> Result<(), BridgeError> {
    Ok(engine()?.edit_queue(|q| q.rename_group(Some(expected_revision), group_id, &name))?)
}

/// Ends a group, or takes only some songs out of it.
#[flutter_rust_bridge::frb(sync)]
pub fn queue_ungroup(
    group_id: u64,
    entries: Option<Vec<u64>>,
    expected_revision: u64,
) -> Result<(), BridgeError> {
    let ids = entries.map(entry_ids);
    Ok(engine()?.edit_queue(|q| q.ungroup(Some(expected_revision), group_id, ids.as_deref()))?)
}

// ---- dislikes ---------------------------------------------------------------------------

pub async fn dislike(track_id: String) -> Result<(), BridgeError> {
    let id = self::track_id(&track_id)?;
    on_engine(move |e| async move { e.dislike(&id).await }).await
}

#[flutter_rust_bridge::frb(sync)]
pub fn undislike(track_id: String) -> Result<(), BridgeError> {
    Ok(engine()?.undislike(&self::track_id(&track_id)?)?)
}

#[flutter_rust_bridge::frb(sync)]
pub fn disliked_track_ids() -> Result<Vec<String>, BridgeError> {
    let ids = engine()?.disliked()?;
    Ok(ids.into_iter().map(|t| t.to_string()).collect())
}
