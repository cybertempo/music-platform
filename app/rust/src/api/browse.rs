//! Album, artist and playlist pages. Each call fetches from the item's source and
//! stores the tracks in the library, so the UI can play them by ID.

use music_core::{AlbumId, ArtistId, PlaylistId, Track};

use super::commands::{SearchItemDto, art, invalid, item_dto, on_engine};
use super::dto::{ArtistRefDto, BridgeError, TrackDto};

#[derive(Debug, Clone)]
pub struct AlbumDto {
    pub id: String,
    pub title: String,
    pub artists: Vec<ArtistRefDto>,
    pub year: Option<u16>,
    pub artwork_url: Option<String>,
    pub tracks: Vec<TrackDto>,
    /// Sum of the known track lengths.
    pub total_duration_ms: u64,
    /// The album has more tracks than were read.
    pub truncated: bool,
}

#[derive(Debug, Clone)]
pub struct AlbumSummaryDto {
    pub id: String,
    pub title: String,
    pub year: Option<u16>,
    pub artwork_url: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ArtistDto {
    pub id: String,
    pub name: String,
    pub artwork_url: Option<String>,
    pub top_tracks: Vec<TrackDto>,
    pub albums: Vec<AlbumSummaryDto>,
}

#[derive(Debug, Clone)]
pub struct PlaylistDto {
    pub id: String,
    pub title: String,
    pub owner: Option<String>,
    pub description: Option<String>,
    pub artwork_url: Option<String>,
    pub tracks: Vec<TrackDto>,
    pub total_duration_ms: u64,
    /// The playlist has more tracks than were read.
    pub truncated: bool,
}

/// A home page row: charts, new releases, recently played.
#[derive(Debug, Clone)]
pub struct ShelfDto {
    pub id: String,
    pub title: String,
    pub items: Vec<SearchItemDto>,
}

#[derive(Debug, Clone)]
pub struct SourceFailureDto {
    pub source: String,
    pub error: BridgeError,
}

#[derive(Debug, Clone)]
pub struct HomeDto {
    pub shelves: Vec<ShelfDto>,
    /// Sources whose rows couldn't load (offline, bot-checked).
    pub failures: Vec<SourceFailureDto>,
}

/// The home page: personal rows (from the library, offline too) then each
/// source's rows.
pub async fn home() -> Result<HomeDto, BridgeError> {
    let h = on_engine(move |e| async move { Ok(e.home().await) }).await?;
    Ok(HomeDto {
        shelves: h
            .shelves
            .iter()
            .map(|s| ShelfDto {
                id: s.id.clone(),
                title: s.title.clone(),
                items: s.items.iter().map(item_dto).collect(),
            })
            .collect(),
        failures: h
            .failures
            .into_iter()
            .map(|(source, e)| SourceFailureDto {
                source: source.to_string(),
                error: e.into(),
            })
            .collect(),
    })
}

fn tracks(t: &[Track]) -> (Vec<TrackDto>, u64) {
    let total = t.iter().filter_map(|t| t.duration_ms).sum();
    (t.iter().map(TrackDto::from).collect(), total)
}

pub async fn album(id: String) -> Result<AlbumDto, BridgeError> {
    let id: AlbumId = id
        .parse()
        .map_err(|_| invalid(format!("not an album id: {id}")))?;
    let d = on_engine(move |e| async move { e.album(&id).await }).await?;
    let (rows, total) = tracks(&d.tracks.items);
    Ok(AlbumDto {
        id: d.album.id.to_string(),
        title: d.album.title,
        artists: d
            .album
            .artists
            .iter()
            .map(|a| ArtistRefDto {
                id: a.id.as_ref().map(|i| i.to_string()),
                name: a.name.clone(),
            })
            .collect(),
        year: d.album.year,
        artwork_url: art(&d.album.artwork),
        tracks: rows,
        total_duration_ms: total,
        truncated: d.tracks.next.is_some(),
    })
}

pub async fn artist(id: String) -> Result<ArtistDto, BridgeError> {
    let id: ArtistId = id
        .parse()
        .map_err(|_| invalid(format!("not an artist id: {id}")))?;
    let d = on_engine(move |e| async move { e.artist(&id).await }).await?;
    Ok(ArtistDto {
        id: d.artist.id.to_string(),
        name: d.artist.name,
        artwork_url: art(&d.artist.artwork),
        top_tracks: d.top_tracks.iter().map(TrackDto::from).collect(),
        albums: d
            .albums
            .items
            .iter()
            .map(|a| AlbumSummaryDto {
                id: a.id.to_string(),
                title: a.title.clone(),
                year: a.year,
                artwork_url: art(&a.artwork),
            })
            .collect(),
    })
}

pub async fn playlist(id: String) -> Result<PlaylistDto, BridgeError> {
    let id: PlaylistId = id
        .parse()
        .map_err(|_| invalid(format!("not a playlist id: {id}")))?;
    let v = on_engine(move |e| async move { e.playlist(&id).await }).await?;
    let (rows, total) = tracks(&v.tracks);
    Ok(PlaylistDto {
        id: v.playlist.id.to_string(),
        title: v.playlist.title,
        owner: v.playlist.owner,
        description: v.playlist.description,
        artwork_url: art(&v.playlist.artwork),
        tracks: rows,
        total_duration_ms: total,
        truncated: v.truncated,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn bad_ids_are_refused_before_touching_the_engine() {
        for r in [
            album("nope".into()).await.err(),
            artist("".into()).await.err(),
            playlist(":x".into()).await.err(),
        ] {
            assert_eq!(r.unwrap().kind, "invalid");
        }
    }
}
