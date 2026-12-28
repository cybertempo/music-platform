//! The listener's taste (`taste` in the UI contract): the first-launch setup and the
//! share of familiar songs in "Made for you".

use music_core::{Artist, ArtistId, Artwork};
use music_recommend::{LANGUAGES, SetupStatus};

use super::commands::{art, invalid, on_engine};
use super::dto::BridgeError;
use super::engine::engine;

#[derive(Debug, Clone, Copy)]
pub enum TasteStatusDto {
    Needed,
    Skipped,
    Done,
}

#[derive(Debug, Clone)]
pub struct TasteLanguageDto {
    pub code: String,
    pub name: String,
    pub native_name: String,
}

#[derive(Debug, Clone)]
pub struct TasteArtistDto {
    pub id: String,
    pub name: String,
    pub artwork_url: Option<String>,
}

impl From<Artist> for TasteArtistDto {
    fn from(a: Artist) -> Self {
        Self {
            id: a.id.to_string(),
            artwork_url: art(&a.artwork),
            name: a.name,
        }
    }
}

/// What the listener chose so far.
#[derive(Debug, Clone)]
pub struct TasteDto {
    pub status: TasteStatusDto,
    pub languages: Vec<String>,
    pub artists: Vec<TasteArtistDto>,
    pub familiar_percent: u8,
}

/// Every language the setup offers, in order.
#[flutter_rust_bridge::frb(sync)]
pub fn taste_languages() -> Vec<TasteLanguageDto> {
    LANGUAGES
        .iter()
        .map(|l| TasteLanguageDto {
            code: l.code.into(),
            name: l.name.into(),
            native_name: l.native.into(),
        })
        .collect()
}

#[flutter_rust_bridge::frb(sync)]
pub fn taste() -> Result<TasteDto, BridgeError> {
    let t = engine()?.taste();
    Ok(TasteDto {
        status: match t.status {
            SetupStatus::Needed => TasteStatusDto::Needed,
            SetupStatus::Skipped => TasteStatusDto::Skipped,
            SetupStatus::Done => TasteStatusDto::Done,
        },
        languages: t.languages,
        artists: t.artists.into_iter().map(Into::into).collect(),
        familiar_percent: t.familiar_percent,
    })
}

#[flutter_rust_bridge::frb(sync)]
pub fn set_taste_languages(codes: Vec<String>) -> Result<(), BridgeError> {
    Ok(engine()?.set_taste_languages(codes)?)
}

/// Adds or removes a favourite artist.
#[flutter_rust_bridge::frb(sync)]
pub fn set_taste_artist(artist: TasteArtistDto, on: bool) -> Result<(), BridgeError> {
    let artist = Artist {
        id: artist_id(&artist.id)?,
        name: artist.name,
        artwork: artist
            .artwork_url
            .map(|url| Artwork {
                url,
                width: None,
                height: None,
            })
            .into_iter()
            .collect(),
    };
    Ok(engine()?.set_taste_artist(artist, on)?)
}

/// Ends the setup, whether the listener finished or skipped it.
#[flutter_rust_bridge::frb(sync)]
pub fn end_taste_setup(skipped: bool) -> Result<(), BridgeError> {
    Ok(engine()?.end_taste_setup(skipped)?)
}

#[flutter_rust_bridge::frb(sync)]
pub fn set_familiar_percent(percent: u8) -> Result<(), BridgeError> {
    Ok(engine()?.set_familiar_percent(percent)?)
}

/// Popular artists in the chosen languages. Pictures are song covers until
/// [`artist_photo`] is asked.
pub async fn suggested_artists() -> Result<Vec<TasteArtistDto>, BridgeError> {
    let a = on_engine(|e| async move { e.suggested_artists().await }).await?;
    Ok(a.into_iter().map(Into::into).collect())
}

pub async fn similar_artists(id: String) -> Result<Vec<TasteArtistDto>, BridgeError> {
    let id = artist_id(&id)?;
    let a = on_engine(move |e| async move { e.similar_artists(&id).await }).await?;
    Ok(a.into_iter().map(Into::into).collect())
}

/// The artist with their own photo.
pub async fn artist_photo(id: String) -> Result<TasteArtistDto, BridgeError> {
    let id = artist_id(&id)?;
    let a = on_engine(move |e| async move { e.artist_photo(&id).await }).await?;
    Ok(a.into())
}

fn artist_id(id: &str) -> Result<ArtistId, BridgeError> {
    id.parse()
        .map_err(|_| invalid(format!("not an artist id: {id}")))
}
