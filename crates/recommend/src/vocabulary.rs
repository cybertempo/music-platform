//! The words a moment's description and a playlist's title can use, and what they mean.
//! To teach the app a word, add it here.

/// One thing a description can ask for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    pub code: &'static str,
    /// Shown to the listener as what was understood.
    pub name: &'static str,
    /// What to search for.
    pub query: &'static str,
    /// Words that mean it both in a description and in a playlist's title.
    pub says: &'static [&'static str],
    /// Words that mean it only in a description.
    pub typed: &'static [&'static str],
    /// For a region: the places in it.
    pub contains: &'static [&'static str],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Mood,
    Style,
    Era,
    Place,
}

const fn e(
    code: &'static str,
    name: &'static str,
    query: &'static str,
    says: &'static [&'static str],
    typed: &'static [&'static str],
) -> Entry {
    Entry {
        code,
        name,
        query,
        says,
        typed,
        contains: &[],
    }
}

#[rustfmt::skip]
pub const MOODS: &[Entry] = &[
    e("party", "Celebration", "party",
      &["party", "dance", "dancefloor", "kuthu", "celebration", "wedding", "bangers"],
      &["parties", "celebrate", "celebrating", "celebratory", "upbeat", "birthday", "marriage", "sangeet", "mehndi", "reception", "dancing", "dj", "club", "house party", "hype", "festive", "festival", "function", "new year"]),
    e("chill", "Chill", "chill",
      &["chill", "chilled", "laid back", "unwind", "lofi", "lo fi", "relax", "relaxing", "mellow", "melodies", "sukoon", "calm"],
      &["chilling", "chillout", "relaxed", "soft", "slow", "melody", "peaceful", "soothing", "easy", "quiet", "rain", "rainy", "evening", "late night", "night", "sunset", "dinner", "background", "coffee", "cafe", "sunday"]),
    e("happy", "Feel good", "feel good",
      &["feel good", "feelgood", "happy", "good vibes", "good mood", "mood booster", "sunshine", "upbeat"],
      &["cheerful", "fun", "joyful", "positive", "morning", "cooking", "cleaning", "summer", "bright"]),
    e("romance", "Romance", "romance",
      &["romance", "romantic", "love", "ishq", "melodies"],
      &["date", "date night", "valentine", "valentines", "anniversary", "crush", "wife", "husband", "girlfriend", "boyfriend"]),
    e("sad", "Heartbreak", "sad songs",
      &["sad", "heartbreak", "heartbroken", "breakup", "broken", "cry", "crying", "melancholy"],
      &["break up", "lonely", "depressed", "depressing", "emotional", "missing", "heart broken", "down"]),
    e("energy", "Workout", "workout",
      &["workout", "beast mode", "cardio", "gym", "pump", "running", "energy", "power"],
      &["work out", "exercise", "training", "run", "jogging", "lifting", "energetic", "motivation", "intense", "sports", "match day"]),
    e("focus", "Focus", "focus",
      &["focus", "study", "studying", "reading", "concentration", "flow state", "coffee shop"],
      &["work", "working", "coding", "concentrate", "homework", "exam", "office", "deep work"]),
    e("drive", "Road trip", "road trip",
      &["road trip", "on the road", "drive", "driving", "highway", "safarnama"],
      &["roadtrip", "car", "travel", "travelling", "traveling", "trip", "long drive", "bike ride", "journey"]),
    e("sleep", "Sleep", "sleep",
      &["sleep", "sleeping", "bedtime", "lullaby", "lullabies"],
      &["sleepy", "bed", "nap", "asleep"]),
];

#[rustfmt::skip]
pub const STYLES: &[Entry] = &[
    e("hiphop", "Hip-hop", "hip hop", &["hip hop", "hiphop", "rap", "trap", "drill"], &["raps", "rapper", "rappers"]),
    e("pop", "Pop", "pop", &["pop"], &[]),
    e("rnb", "R&B", "r&b", &["r b", "rnb", "soul"], &[]),
    e("rock", "Rock", "rock", &["rock", "metal", "punk", "grunge"], &["rocks"]),
    e("electronic", "Electronic", "electronic", &["electronic", "edm", "house", "techno", "trance", "electro"], &[]),
    e("indie", "Indie", "indie", &["indie"], &["independent"]),
    e("acoustic", "Acoustic", "acoustic", &["acoustic", "unplugged"], &["guitar"]),
    e("jazz", "Jazz", "jazz", &["jazz"], &[]),
    e("classical", "Classical", "classical", &["classical", "carnatic", "hindustani", "piano"], &["orchestra"]),
    e("devotional", "Devotional", "devotional", &["devotional", "bhakti", "bhajan", "bhajans", "worship", "gospel"], &["prayer", "temple", "church", "spiritual", "religious"]),
    e("instrumental", "Instrumental", "instrumental", &["instrumental", "instrumentals"], &["no lyrics", "without lyrics", "no words", "no vocals"]),
];

/// The decades come first, so "80s" isn't only read as old.
#[rustfmt::skip]
pub const ERAS: &[Entry] = &[
    e("60s", "60s", "60s", &["60s", "1960s"], &["sixties"]),
    e("70s", "70s", "70s", &["70s", "1970s"], &["seventies"]),
    e("80s", "80s", "80s", &["80s", "1980s"], &["eighties"]),
    e("90s", "90s", "90s", &["90s", "1990s"], &["nineties"]),
    e("00s", "2000s", "00s", &["00s", "2000s"], &["y2k"]),
    e("10s", "2010s", "10s", &["10s", "2010s"], &[]),
    e("old", "Old songs", "retro",
      &["old", "retro", "classic", "classics", "golden", "evergreen", "vintage", "timeless", "oldies", "60s", "70s", "80s", "90s"],
      &["older", "olden", "nostalgia", "nostalgic", "childhood", "throwback"]),
    e("new", "New songs", "new",
      &["new", "latest", "fresh", "hitlist", "hot", "2024", "2025", "2026", "2027"],
      &["newest", "recent", "trending", "modern", "current"]),
];

pub const REGIONS: &[Entry] = &[Entry {
    code: "indian",
    name: "Indian",
    query: "Indian",
    says: &["indian", "india", "desi", "i pop"],
    typed: &["indians"],
    contains: &[
        "hi", "ml", "ta", "te", "kn", "pa", "bn", "mr", "gu", "haryanvi", "bhojpuri",
    ],
}];

/// Languages and countries. Every language of the setup is here under the same code.
/// Songs aren't labelled with a country, so a country means its main language.
pub const fn places() -> &'static [Entry] {
    PLACES
}

#[rustfmt::skip]
const PLACES: &[Entry] = &[
    e("en", "English", "English", &["english"], &["american", "america", "usa", "uk", "british", "western", "hollywood"]),
    e("hi", "Hindi", "Bollywood", &["hindi", "bollywood"], &["north indian"]),
    e("ml", "Malayalam", "Malayalam", &["malayalam", "mollywood"], &["kerala", "malayali", "mallu"]),
    e("ta", "Tamil", "Tamil", &["tamil", "kollywood", "kuthu"], &["tamil nadu", "tamilnadu"]),
    e("te", "Telugu", "Telugu", &["telugu", "tollywood"], &["andhra", "telangana"]),
    e("kn", "Kannada", "Kannada", &["kannada", "sandalwood"], &["karnataka"]),
    e("pa", "Punjabi", "Punjabi", &["punjabi", "punjab"], &["bhangra"]),
    e("bn", "Bengali", "Bengali", &["bengali", "bangla"], &["bangladesh", "bangladeshi", "kolkata"]),
    e("mr", "Marathi", "Marathi", &["marathi"], &["maharashtra"]),
    e("gu", "Gujarati", "Gujarati", &["gujarati"], &["gujarat", "garba"]),
    e("haryanvi", "Haryanvi", "Haryanvi", &["haryanvi"], &["haryana"]),
    e("bhojpuri", "Bhojpuri", "Bhojpuri", &["bhojpuri"], &["bihar"]),
    e("ur", "Urdu", "Urdu", &["urdu", "pakistani", "pakistan"], &["coke studio"]),
    e("ar", "Arabic", "Arabic", &["arabic", "arab", "khaleeji", "khaliji"], &["egypt", "egyptian", "lebanon", "lebanese", "saudi", "emirati", "dubai", "gulf"]),
    e("es", "Spanish", "Latin", &["spanish", "latin", "latino", "reggaeton", "espanol", "salsa", "bachata"], &["spain", "mexico", "mexican", "colombia", "colombian", "argentina", "puerto rico"]),
    e("pt", "Portuguese", "Brazil", &["portuguese", "brazil", "brasil", "brazilian", "sertanejo", "pagode", "samba", "bossa nova"], &["portugal"]),
    e("fr", "French", "French", &["french", "francaise"], &["france", "paris"]),
    e("de", "German", "German", &["german", "deutsch", "deutschpop", "deutschrap"], &["germany"]),
    e("it", "Italian", "Italian", &["italian", "italia"], &["italy"]),
    e("ko", "Korean", "K-pop", &["korean", "k pop", "kpop", "korea"], &["south korea"]),
    e("ja", "Japanese", "J-pop", &["japanese", "j pop", "jpop", "anime", "japan"], &["city pop"]),
    e("zh", "Chinese", "Mandopop", &["chinese", "mandopop", "cantopop", "mandarin", "cantonese"], &["china", "taiwan", "hong kong"]),
    e("tr", "Turkish", "Turkish", &["turkish", "turkce"], &["turkey"]),
    e("ru", "Russian", "Russian", &["russian"], &["russia"]),
    e("id", "Indonesian", "Indonesian", &["indonesian", "indonesia", "dangdut", "dut"], &[]),
    e("fil", "Filipino", "OPM", &["filipino", "opm", "pinoy"], &["philippines", "tagalog"]),
    e("african", "African", "Afrobeats", &["african", "afrobeats", "afrobeat", "amapiano", "naija"], &["africa", "nigeria", "nigerian", "ghana", "south africa"]),
    e("thai", "Thai", "Thai", &["thai"], &["thailand"]),
    e("vietnamese", "Vietnamese", "Vietnamese", &["vietnamese", "v pop"], &["vietnam"]),
    e("malay", "Malay", "Malay", &["malay"], &["malaysia", "malaysian"]),
    e("sinhala", "Sinhala", "Sinhala", &["sinhala"], &["sri lanka", "sri lankan"]),
    e("nepali", "Nepali", "Nepali", &["nepali"], &["nepal", "nepalese"]),
    e("persian", "Persian", "Persian", &["persian", "farsi"], &["iran", "iranian"]),
    e("greek", "Greek", "Greek", &["greek"], &["greece"]),
    e("polish", "Polish", "Polish", &["polish"], &["poland"]),
    e("dutch", "Dutch", "Dutch", &["dutch"], &["netherlands", "holland"]),
    e("swedish", "Swedish", "Swedish", &["swedish"], &["sweden"]),
];

/// The music is for them, not for the listener.
#[rustfmt::skip]
pub const OTHERS: &[&str] = &[
    "parents", "parent", "mom", "mum", "mother", "amma", "dad", "father", "achan", "appa",
    "grandma", "grandpa", "grandmother", "grandfather", "grandparents", "family", "guests",
    "relatives", "uncle", "aunt", "aunty", "them", "they", "his", "her", "their",
];

/// A playlist about one of these is only for who asks for it.
pub const SEASONAL: &[&str] = &["christmas", "xmas", "halloween"];

pub const NOT: &[&str] = &["no", "not", "without", "except", "dont", "avoid", "minus"];

/// Words that say nothing about the music.
#[rustfmt::skip]
pub const FILLER: &[&str] = &[
    "a", "about", "all", "also", "am", "an", "and", "any", "are", "as", "at", "be", "but",
    "by", "can", "feeling", "feels", "few", "for", "from", "genre", "get", "give", "good",
    "great", "having", "hear", "hearing", "hits", "hit", "i", "im", "in", "into", "is", "it",
    "its", "just", "kind", "kinda", "language", "like", "likes", "listen", "listening",
    "listens", "little", "lot", "lots", "make", "maybe", "me", "mode", "mood", "more", "most",
    "music", "my", "need", "nice", "now", "of", "on", "one", "only", "or", "our", "playlist",
    "play", "playing", "please", "really", "right", "s", "so", "some", "something", "song",
    "songs", "sort", "stuff", "that", "the", "these", "this", "time", "to", "today", "tonight",
    "track", "tracks", "tune", "tunes", "type", "up", "us", "very", "vibe", "vibes", "vibey",
    "want", "wants", "we", "were", "when", "where", "which", "while", "who", "with", "would",
    "you", "country", "sing", "sung", "film", "movie", "bit", "best", "favourite", "favorite",
    "around", "home", "day", "friends", "people", "watching", "nor",
];

/// Lower case, with single spaces between and around the words: `K-Pop "Party"` becomes
/// ` k pop party `. Apostrophes go without a space, so `90's` is `90s`.
pub fn words(s: &str) -> String {
    let mut out = String::from(" ");
    for c in s.chars().flat_map(char::to_lowercase) {
        if c.is_alphanumeric() {
            out.push(c);
        } else if !matches!(c, '\'' | '\u{2019}') && !out.ends_with(' ') {
            out.push(' ');
        }
    }
    if !out.ends_with(' ') {
        out.push(' ');
    }
    out
}
