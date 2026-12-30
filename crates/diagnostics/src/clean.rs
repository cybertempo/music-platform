//! Takes everything private out of a text before it is kept.
//!
//! Error messages quote whatever they were about: a signed stream link, a song's file
//! name, a home server's address. Removing too much only makes a report a little less
//! useful, so whatever can't be told apart goes.

use std::net::{Ipv4Addr, Ipv6Addr};

/// Hosts everybody's app talks to. Only the part named here is kept: the full name of a
/// YouTube audio host gives away the listener's town and provider.
const PUBLIC_HOSTS: [&str; 8] = [
    "youtube.com",
    "googlevideo.com",
    "googleapis.com",
    "github.com",
    "githubusercontent.com",
    "lrclib.net",
    "musicbrainz.org",
    "coverartarchive.org",
];

/// Links that hold no spaces.
const WEB: [&str; 7] = [
    "http://", "https://", "tcp://", "tls://", "udp://", "ws://", "wss://",
];

const SECRET_KEYS: [&str; 15] = [
    "sig",
    "signature",
    "lsig",
    "token",
    "access_token",
    "refresh_token",
    "key",
    "api_key",
    "auth",
    "password",
    "passwd",
    "secret",
    "session",
    "pot",
    "visitor_data",
];

/// After these words the rest of the text is the secret.
const SECRET_HEADERS: [&str; 5] = [
    "cookie:",
    "set-cookie:",
    "authorization:",
    "bearer",
    "proxy-authorization:",
];

const FILE_ENDINGS: [&str; 20] = [
    ".mp3", ".flac", ".m4a", ".opus", ".ogg", ".wav", ".webm", ".aac", ".alac", ".aiff", ".wma",
    ".mka", ".mp4", ".part", ".lrc", ".jpg", ".png", ".db", ".json", ".m3u",
];

/// `text` on one line, at most `max` characters, without links, file names, addresses,
/// secrets and IDs.
pub fn clean(text: &str, max: usize) -> String {
    let mut out: Vec<String> = Vec::new();
    for w in text.split_whitespace() {
        let lower = w.to_lowercase();
        let bare = lower.trim_matches(|c: char| !c.is_alphanumeric());
        if WEB.iter().any(|s| lower.contains(s)) {
            out.push("<link>".into());
        } else if SECRET_HEADERS.iter().any(|h| lower.ends_with(h)) {
            out.push("<secret>".into());
            break;
        } else if has_secret(&lower) {
            out.push("<secret>".into());
        } else if is_path(&lower) {
            // A file name may hold spaces and quotes, so nobody can tell where it ends.
            out.push("<file>".into());
            break;
        } else if FILE_ENDINGS.iter().any(|e| bare.ends_with(e)) {
            // Nor where it began.
            let start = out
                .iter()
                .rposition(|w| w.ends_with(':') || w.starts_with(['"', '\'', '`', '“', '‘']))
                .map_or(2, |i| if out[i].ends_with(':') { i + 1 } else { i });
            out.truncate(start);
            out.push("<file>".into());
        } else if bare.contains('@') && bare.contains('.') {
            out.push("<address>".into());
        } else {
            out.push(word(w));
        }
    }
    out.join(" ").chars().take(max).collect()
}

fn is_path(w: &str) -> bool {
    let w = w.trim_start_matches(|c: char| !c.is_alphanumeric() && !"/\\~".contains(c));
    w.starts_with(['/', '\\']) || w.starts_with("~/") || w.contains(":\\") || w.contains("://")
}

/// `sig=abc`, `"token":"abc"`
fn has_secret(w: &str) -> bool {
    w.split(['?', '&', ',', ';', '{']).any(|pair| {
        pair.split_once(['=', ':']).is_some_and(|(k, v)| {
            let k = k.trim_matches(|c: char| !c.is_alphanumeric());
            !v.is_empty() && SECRET_KEYS.contains(&k)
        })
    })
}

/// One word, with the addresses and IDs in it replaced.
fn word(w: &str) -> String {
    let core = w.trim_matches(|c: char| !c.is_alphanumeric());
    if let Some(new) = address(core) {
        return w.replacen(core, &new, 1);
    }
    let mut out = String::new();
    let mut rest = w;
    while !rest.is_empty() {
        let id = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
        let n = rest.find(|c| !id(c)).unwrap_or(rest.len());
        let (piece, tail) = rest.split_at(n);
        out.push_str(if is_id(piece) { "<id>" } else { piece });
        let skip = tail.chars().next().map_or(0, char::len_utf8);
        out.push_str(&tail[..skip]);
        rest = &tail[skip..];
    }
    out
}

/// What to say instead of a host name or network address; `None` if it isn't one.
fn address(w: &str) -> Option<String> {
    let host = match w.rsplit_once(':') {
        Some((h, port)) if !h.contains(':') && port.parse::<u16>().is_ok() => h,
        _ => w,
    };
    if let Ok(ip) = host.parse::<Ipv4Addr>() {
        return (!ip.is_loopback()).then(|| "<address>".into());
    }
    let v6 = w.split(']').next().unwrap_or(w);
    if v6.matches(':').count() >= 2
        && let Ok(ip) = v6.parse::<Ipv6Addr>()
    {
        return (!ip.is_loopback()).then(|| "<address>".into());
    }
    let (_, last) = host.rsplit_once('.')?;
    let named = host
        .chars()
        .all(|c| c.is_alphanumeric() || ".-_".contains(c));
    // `java.net.SocketTimeoutException` is a name for an error, not a host.
    if !named || last.len() < 2 || !last.chars().all(char::is_lowercase) {
        return None;
    }
    let host = host.to_lowercase();
    let public = PUBLIC_HOSTS
        .iter()
        .find(|p| host == **p || host.ends_with(&format!(".{p}")));
    Some(public.map_or_else(|| "<address>".into(), |p| (*p).into()))
}

/// Letters of both cases and digits mixed (a YouTube ID, a token), or anything very long.
fn is_id(w: &str) -> bool {
    let has = |f: fn(&char) -> bool| w.chars().any(|c| f(&c));
    let digits = has(char::is_ascii_digit);
    (w.len() >= 11 && digits && has(char::is_ascii_uppercase) && has(char::is_ascii_lowercase))
        || (w.len() >= 16 && digits && w.chars().all(|c| c.is_ascii_hexdigit()))
        || w.len() >= 40
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(s: &str) -> String {
        clean(s, 300)
    }

    #[test]
    fn links_and_secrets_go() {
        assert_eq!(
            c("Failed to open https://rr3.googlevideo.com/x?sig=SECRET\n now"),
            "Failed to open <link> now"
        );
        assert_eq!(
            c("bad reply token=abc, status 403"),
            "bad reply <secret> status 403"
        );
        assert_eq!(c("Cookie: SID=1; HSID=2"), "<secret>");
        assert_eq!(c("sent Authorization: Bearer x y"), "sent <secret>");
        assert_eq!(c(r#"got {"access_token":"abc"} back"#), "got <secret> back");
    }

    #[test]
    fn files_go() {
        for file in [
            "'/storage/emulated/0/Music/Don't Stop.flac'",
            "file:///sdcard/My Song.mp3",
            r"C:\Users\me\My Song.mp3",
            r"\\nas\music\My Song.mp3",
            "~/Music/My Song.mp3",
            "/data/My Song.mp3",
            "My Song.mp3",
            "'My Own Song.mp3'",
        ] {
            assert_eq!(c(&format!("can't open {file}")), "can't open <file>");
        }
        assert_eq!(
            c("damaged file: My Song.mp3 (short)"),
            "damaged file: <file> (short)"
        );
    }

    #[test]
    fn addresses_go() {
        assert_eq!(c("no route to 192.168.1.20:4533"), "no route to <address>");
        assert_eq!(c("no route to [fd00::1]:80"), "no route to [<address>");
        assert_eq!(
            c("lookup of music.my-house.example failed"),
            "lookup of <address> failed"
        );
        assert_eq!(c("mail me@example.com"), "mail <address>");
        assert_eq!(
            c("dns error: rr3---sn-hju7en.googlevideo.com."),
            "dns error: googlevideo.com."
        );
    }

    #[test]
    fn ids_go() {
        assert_eq!(
            c("no resolver for ytmusic:dQw4w9WgXcQ"),
            "no resolver for ytmusic:<id>"
        );
        assert_eq!(c("asset 0123456789abcdef0123"), "asset <id>");
    }

    #[test]
    fn what_explains_the_problem_stays() {
        for s in [
            "network error: HTTP 503",
            "tcp: Connection to 127.0.0.1:4000 failed: Connection refused",
            "java.net.SocketTimeoutException after 30 s",
            "newpipe/0.27.1 took longer than 30s",
            "i/o: No space left on device (os error 28)",
            "expected audio/webm, got text/html",
            "chunk 3: got 5 bytes, expected 1048576",
        ] {
            assert_eq!(c(s), s);
        }
    }

    #[test]
    fn long_texts_are_cut_between_characters() {
        assert_eq!(c(&"é ".repeat(1000)).chars().count(), 300);
    }
}
