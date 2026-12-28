//! Languages the listener can pick, and what to search for to find their music.

/// `code` is ISO 639-1 (639-2 where there is none). Never reuse or change a code: it is
/// stored in the listener's library.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Language {
    pub code: &'static str,
    pub name: &'static str,
    pub native: &'static str,
    /// Playlist search that finds popular songs in it.
    pub query: &'static str,
}

impl Language {
    /// Whether a playlist title names this language's music. "Malayalam hits" is about
    /// Malayalam; a search also returns loosely related playlists.
    pub fn names(&self, title: &str) -> bool {
        let word = self.query.split(' ').next().unwrap_or(self.query);
        title.to_lowercase().contains(&word.to_lowercase())
    }
}

const fn l(
    code: &'static str,
    name: &'static str,
    native: &'static str,
    query: &'static str,
) -> Language {
    Language {
        code,
        name,
        native,
        query,
    }
}

/// In the order they are offered. The queries were checked against YouTube Music's own
/// playlists (`crates/engine/tests/taste_live.rs`); re-run that after changing one.
pub const LANGUAGES: &[Language] = &[
    l("en", "English", "English", "pop hits"),
    l("hi", "Hindi", "हिन्दी", "Hindi hits"),
    l("ml", "Malayalam", "മലയാളം", "Malayalam hits"),
    l("ta", "Tamil", "தமிழ்", "Tamil hits"),
    l("te", "Telugu", "తెలుగు", "Telugu hits"),
    l("kn", "Kannada", "ಕನ್ನಡ", "Kannada hits"),
    l("pa", "Punjabi", "ਪੰਜਾਬੀ", "Punjabi hits"),
    l("bn", "Bengali", "বাংলা", "Bengali"),
    l("mr", "Marathi", "मराठी", "Marathi hits"),
    l("gu", "Gujarati", "ગુજરાતી", "Gujarati hits"),
    l("ur", "Urdu", "اردو", "Urdu hits"),
    l("ar", "Arabic", "العربية", "Arabic hits"),
    l("es", "Spanish", "Español", "Latin hits"),
    l("pt", "Portuguese", "Português", "Brazil hits"),
    l("fr", "French", "Français", "French hits"),
    l("de", "German", "Deutsch", "Deutschpop hits"),
    l("it", "Italian", "Italiano", "Italian hits"),
    l("ko", "Korean", "한국어", "K-pop hits"),
    l("ja", "Japanese", "日本語", "J-pop hits"),
    l("zh", "Chinese", "中文", "Mandopop hits"),
    l("tr", "Turkish", "Türkçe", "Turkish hits"),
    l("ru", "Russian", "Русский", "Russian pop"),
    l("id", "Indonesian", "Bahasa Indonesia", "Indonesian hits"),
    l("fil", "Filipino", "Filipino", "OPM hits"),
];

pub fn language(code: &str) -> Option<&'static Language> {
    LANGUAGES.iter().find(|l| l.code == code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_unique_and_found() {
        for (i, l) in LANGUAGES.iter().enumerate() {
            assert!(LANGUAGES[i + 1..].iter().all(|o| o.code != l.code));
            assert_eq!(language(l.code), Some(l));
        }
        assert!(language("xx").is_none());
    }

    #[test]
    fn a_title_names_its_language() {
        let ml = language("ml").unwrap();
        assert!(ml.names("Hot Hits malayalam"));
        assert!(!ml.names("Tamil Romance"));
    }
}
