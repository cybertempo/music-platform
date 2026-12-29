use std::path::Path;

use lofty::config::WriteOptions;
use lofty::file::{AudioFile, TaggedFileExt};
use lofty::picture::{MimeType, Picture, PictureType};
use lofty::tag::{ItemKey, Tag};

use crate::{Error, Result};

/// What to put inside a song's file. `None` leaves that part out.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Tags {
    pub info: Option<InfoTags>,
    pub cover: Option<Cover>,
    /// Plain words, or timed lines in LRC form (`[01:02.50] words`).
    pub lyrics: Option<String>,
    pub credits: Option<CreditTags>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct InfoTags {
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub year: Option<u16>,
    pub track_number: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct CreditTags {
    pub singers: Vec<String>,
    pub composers: Vec<String>,
    pub lyricists: Vec<String>,
    /// Everyone else, as "Name (role)".
    pub others: Vec<String>,
    pub year: Option<u16>,
    pub genre: Option<String>,
}

impl CreditTags {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// A JPEG or PNG picture.
#[derive(Debug, Clone, PartialEq)]
pub struct Cover {
    data: Vec<u8>,
    png: bool,
}

impl Cover {
    /// `None` when `data` is neither JPEG nor PNG.
    pub fn new(data: Vec<u8>) -> Option<Self> {
        let png = data.starts_with(b"\x89PNG\r\n\x1a\n");
        (png || data.starts_with(&[0xff, 0xd8, 0xff])).then_some(Self { data, png })
    }
    pub fn data(&self) -> &[u8] {
        &self.data
    }
    pub fn extension(&self) -> &'static str {
        if self.png { "png" } else { "jpg" }
    }
}

/// Replaces every tag in `path` with `tags`. Works on `.opus` and `.m4a`. It rewrites the
/// file in place, so give it a working copy.
pub fn write_tags(path: &Path, tags: &Tags) -> Result<()> {
    let mut file = lofty::read_from_path(path).map_err(|e| Error::Tags(e.to_string()))?;
    let mut tag = Tag::new(file.primary_tag_type());
    let mut put = |key: ItemKey, value: &str| {
        if !value.trim().is_empty() {
            tag.insert_text(key, value.trim().to_owned());
        }
    };
    let mut year = None;
    if let Some(i) = &tags.info {
        put(ItemKey::TrackTitle, &i.title);
        put(ItemKey::TrackArtist, &i.artist);
        put(ItemKey::AlbumTitle, i.album.as_deref().unwrap_or(""));
        if let Some(n) = i.track_number {
            put(ItemKey::TrackNumber, &n.to_string());
        }
        year = i.year;
    }
    if let Some(c) = &tags.credits {
        put(ItemKey::Performer, &c.singers.join(", "));
        put(ItemKey::Composer, &c.composers.join(", "));
        put(ItemKey::Lyricist, &c.lyricists.join(", "));
        put(ItemKey::Genre, c.genre.as_deref().unwrap_or(""));
        put(ItemKey::Comment, &c.others.join("\n"));
        year = year.or(c.year);
    }
    if let Some(y) = year {
        put(ItemKey::RecordingDate, &y.to_string());
    }
    if let Some(l) = &tags.lyrics {
        put(ItemKey::Lyrics, l);
    }
    if let Some(c) = &tags.cover {
        let mime = if c.png { MimeType::Png } else { MimeType::Jpeg };
        tag.push_picture(
            Picture::unchecked(c.data.clone())
                .pic_type(PictureType::CoverFront)
                .mime_type(mime)
                .build(),
        );
    }
    file.clear();
    file.insert_tag(tag);
    file.save_to_path(path, WriteOptions::default())
        .map_err(|e| Error::Tags(e.to_string()))
}

/// What [`write_tags`] put in `path`.
pub fn read_tags(path: &Path) -> Result<Tags> {
    let file = lofty::read_from_path(path).map_err(|e| Error::Tags(e.to_string()))?;
    let Some(tag) = file.primary_tag() else {
        return Ok(Tags::default());
    };
    let text = |key| {
        let found = tag.get_string(key).map(str::to_owned);
        found.filter(|s| !s.trim().is_empty())
    };
    // Joined names stay joined: writing them again gives the same text.
    let names = |key| text(key).into_iter().collect::<Vec<_>>();
    let mut credits = CreditTags {
        singers: names(ItemKey::Performer),
        composers: names(ItemKey::Composer),
        lyricists: names(ItemKey::Lyricist),
        others: text(ItemKey::Comment)
            .map(|s| s.lines().map(str::to_owned).collect())
            .unwrap_or_default(),
        year: None,
        genre: text(ItemKey::Genre),
    };
    if !credits.is_empty() {
        credits.year =
            text(ItemKey::RecordingDate).and_then(|d| d.get(..4).and_then(|y| y.parse().ok()));
    }
    let cover = tag.pictures().first();
    Ok(Tags {
        info: text(ItemKey::TrackTitle).map(|title| InfoTags {
            title,
            artist: text(ItemKey::TrackArtist).unwrap_or_default(),
            album: text(ItemKey::AlbumTitle),
            year: text(ItemKey::RecordingDate).and_then(|d| d.get(..4)?.parse().ok()),
            track_number: text(ItemKey::TrackNumber).and_then(|n| n.parse().ok()),
        }),
        cover: cover.and_then(|p| Cover::new(p.data().to_vec())),
        lyrics: text(ItemKey::Lyrics),
        credits: (!credits.is_empty()).then_some(credits),
    })
}
