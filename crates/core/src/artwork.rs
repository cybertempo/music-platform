//! Cover images at the size they are shown.
//!
//! YouTube Music lists covers as small thumbnails (60 and 120 px in search results), but
//! its image server makes any size asked for in the URL. So the largest listed thumbnail
//! only names the picture; [`cover_url`] asks for it at full size.

use crate::model::{Artwork, best_artwork};

/// Longer side of a full-size cover: enough for a phone's full width.
pub const COVER_PX: u32 = 1200;

/// The sharpest version of a cover, for the player, the system and saved songs.
/// Screens that draw it smaller ask for a smaller one with [`resized`].
pub fn cover_url(art: &[Artwork]) -> Option<String> {
    best_artwork(art, None).map(|a| resized(&a.url, COVER_PX).unwrap_or_else(|| a.url.clone()))
}

/// `url` with its longer side at `px`, keeping its shape. `None` when its server has no
/// other sizes (local files, other providers), so use `url` as it is.
pub fn resized(url: &str, px: u32) -> Option<String> {
    let (host, path) = url.strip_prefix("https://")?.split_once('/')?;
    let served_by = |domain: &str| {
        host.strip_suffix(domain)
            .is_some_and(|sub| sub.is_empty() || sub.ends_with('.'))
    };
    if served_by("googleusercontent.com") || served_by("ggpht.com") {
        let (picture, options) = url.rsplit_once('=')?;
        return Some(format!("{picture}={}", with_size(options, px)?));
    }
    if served_by("ytimg.com") {
        // A video's frame. The query asks for a small copy of the 1280x720 one.
        let (file, _) = path.split_once('?')?;
        return file
            .ends_with("/hq720.jpg")
            .then(|| format!("https://{host}/{file}"));
    }
    None
}

/// Rewrites the size in options like `w120-h120-l90-rj` or `s192`.
fn with_size(options: &str, px: u32) -> Option<String> {
    let mut parts: Vec<String> = options.split('-').map(str::to_owned).collect();
    let find = |key: char| {
        parts.iter().enumerate().find_map(|(i, p)| {
            let n = p.strip_prefix(key)?.parse::<u32>().ok()?;
            (n > 0).then_some((i, n))
        })
    };
    let sides: Vec<(char, usize, u32)> = ['s', 'w', 'h']
        .into_iter()
        .filter_map(|k| find(k).map(|(i, n)| (k, i, n)))
        .collect();
    let longest = u64::from(sides.iter().map(|s| s.2).max()?);
    for (key, i, n) in sides {
        let scaled = (u64::from(n) * u64::from(px) / longest).max(1);
        parts[i] = format!("{key}{scaled}");
    }
    Some(parts.join("-"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PIC: &str = "https://yt3.googleusercontent.com/UAA-RHT1_go";

    fn art(url: &str, w: u32) -> Artwork {
        Artwork {
            url: url.into(),
            width: Some(w),
            height: Some(w),
        }
    }

    #[test]
    fn small_thumbnails_become_full_covers() {
        let listed = [
            art(&format!("{PIC}=w60-h60-l90-rj"), 60),
            art(&format!("{PIC}=w120-h120-l90-rj"), 120),
        ];
        assert_eq!(
            cover_url(&listed),
            Some(format!("{PIC}=w1200-h1200-l90-rj"))
        );
        assert_eq!(cover_url(&[]), None);
    }

    #[test]
    fn songs_stored_with_only_a_small_cover_get_the_full_one() {
        let stored = r#"[{"url":"https://yt3.googleusercontent.com/UAA-RHT1_go=w60-h60-l90-rj","width":60,"height":60}]"#;
        let art: Vec<Artwork> = serde_json::from_str(stored).unwrap();
        assert_eq!(cover_url(&art), Some(format!("{PIC}=w1200-h1200-l90-rj")));
    }

    #[test]
    fn shape_and_other_options_stay() {
        let wide = format!("{PIC}=w540-h225-p-l90-rj");
        assert_eq!(
            resized(&wide, 1200),
            Some(format!("{PIC}=w1200-h500-p-l90-rj"))
        );
        assert_eq!(
            resized(&format!("{PIC}=s192"), 1200),
            Some(format!("{PIC}=s1200"))
        );
        assert_eq!(
            resized("https://lh3.ggpht.com/a=s88-c", 226),
            Some("https://lh3.ggpht.com/a=s226-c".into())
        );
    }

    #[test]
    fn video_frames_use_the_full_one_when_there_is_one() {
        assert_eq!(
            resized("https://i.ytimg.com/vi/abc/hq720.jpg?sqp=x&rs=y", 1200),
            Some("https://i.ytimg.com/vi/abc/hq720.jpg".into())
        );
        let small = "https://i.ytimg.com/vi/abc/hqdefault.jpg?sqp=x";
        assert_eq!(resized(small, 1200), None);
        assert_eq!(cover_url(&[art(small, 400)]), Some(small.into()));
    }

    #[test]
    fn other_servers_and_odd_urls_are_left_alone() {
        for url in [
            "file:///music/a=w60-h60.jpg",
            "https://covers.example/a=w60-h60",
            "https://evilgoogleusercontent.com/a=w60-h60",
            "https://yt3.googleusercontent.com/plain",
            "https://yt3.googleusercontent.com/a=rj",
            "https://yt3.googleusercontent.com/a=w0-h0",
            "",
        ] {
            assert_eq!(resized(url, 1200), None, "{url}");
        }
    }
}
