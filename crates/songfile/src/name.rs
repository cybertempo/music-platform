/// Longest name, in bytes, without the extension. File systems allow 255; this leaves
/// room for " (2)", ".part" and the extension.
const MAX_BYTES: usize = 200;

/// `Artist - Title`, without what Android, Windows or macOS refuse in a file name.
/// Every script is kept as it is.
pub fn file_name(artist: &str, title: &str) -> String {
    let title = clean(title);
    let artist = clean(artist);
    let full = match (artist.is_empty(), title.is_empty()) {
        (_, true) => "Unknown song".to_owned(),
        (true, false) => title,
        (false, false) => format!("{artist} - {title}"),
    };
    let mut end = full.len().min(MAX_BYTES);
    while !full.is_char_boundary(end) {
        end -= 1;
    }
    let name = full[..end].trim_end_matches(['.', ' ']);
    // Windows keeps these names for devices, whatever the extension.
    let stem = name.split('.').next().unwrap_or(name).to_ascii_uppercase();
    let numbered = |p: &str| {
        stem.strip_prefix(p)
            .is_some_and(|n| n.len() == 1 && n.as_bytes()[0].is_ascii_digit())
    };
    if matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL") || numbered("COM") || numbered("LPT")
    {
        return format!("_{name}");
    }
    name.to_owned()
}

fn clean(s: &str) -> String {
    let safe: String = s
        .chars()
        .map(|c| match c {
            '"' => '\'',
            '/' | '\\' | '|' | ':' => '-',
            '*' | '?' | '<' | '>' => ' ',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect();
    let joined = safe.split_whitespace().collect::<Vec<_>>().join(" ");
    // A leading dot would hide the file.
    joined.trim_matches(['.', ' ']).to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_readable_and_safe() {
        assert_eq!(
            file_name("Sachin-Jigar", "Aaj Ki Raat (From \"Stree 2\")"),
            "Sachin-Jigar - Aaj Ki Raat (From 'Stree 2')"
        );
        assert_eq!(file_name("AC/DC", "What?: a\tb"), "AC-DC - What - a b");
        assert_eq!(file_name("", "..hidden.. "), "hidden");
        assert_eq!(file_name("", "???"), "Unknown song");
        assert_eq!(file_name("", "con"), "_con");
    }

    #[test]
    fn long_names_are_cut_between_characters() {
        let n = file_name("വിജയ് യേശുദാസ്", &"മലരേ".repeat(60));
        assert!(n.len() <= MAX_BYTES && n.starts_with("വിജയ്"));
    }
}
