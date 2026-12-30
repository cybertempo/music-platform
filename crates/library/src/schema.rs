//! Schema migrations. Each entry moves the database one version forward and runs in
//! one transaction with the `user_version` bump, so a crash leaves the old version
//! intact. Never edit a released migration: add a new one.

pub(crate) const MIGRATIONS: &[&str] = &[
    // 1: M1 library.
    r#"
    CREATE TABLE tracks (
        id          TEXT PRIMARY KEY,
        json        TEXT NOT NULL,
        updated_at  INTEGER NOT NULL
    );

    CREATE TABLE likes (
        track_id    TEXT PRIMARY KEY,
        liked_at    INTEGER NOT NULL
    );

    CREATE TABLE blocks (
        id          INTEGER PRIMARY KEY,
        kind        TEXT NOT NULL CHECK (kind IN ('artist', 'track')),
        target      TEXT NOT NULL,
        created_at  INTEGER NOT NULL,
        UNIQUE (kind, target)
    );

    CREATE TABLE playlists (
        id           TEXT PRIMARY KEY,
        title        TEXT NOT NULL,
        description  TEXT NOT NULL DEFAULT '',
        revision     INTEGER NOT NULL DEFAULT 0,
        created_at   INTEGER NOT NULL,
        updated_at   INTEGER NOT NULL,
        -- Set by delete; cleared by undo. Rows are purged later.
        deleted_at   INTEGER,
        -- Saved for offline: every entry is pinned with this playlist as the reason.
        saved        INTEGER NOT NULL DEFAULT 0
    );

    CREATE TABLE playlist_entries (
        entry_id     INTEGER PRIMARY KEY,
        playlist_id  TEXT NOT NULL REFERENCES playlists(id) ON DELETE CASCADE,
        track_id     TEXT NOT NULL,
        position     INTEGER NOT NULL
    );
    CREATE INDEX playlist_entries_by_position ON playlist_entries(playlist_id, position);

    CREATE TABLE downloads (
        track_id     TEXT PRIMARY KEY,
        state        TEXT NOT NULL CHECK (state IN ('queued', 'partial', 'ready', 'failed')),
        path         TEXT,
        bytes        INTEGER NOT NULL DEFAULT 0,
        format       TEXT,
        failure      TEXT,
        verified_at  INTEGER,
        updated_at   INTEGER NOT NULL
    );

    -- Why a track is kept offline. A download is deletable once it has no pins.
    CREATE TABLE pins (
        track_id     TEXT NOT NULL,
        kind         TEXT NOT NULL CHECK (kind IN ('manual', 'playlist', 'automatic')),
        ref          TEXT NOT NULL DEFAULT '',
        created_at   INTEGER NOT NULL,
        PRIMARY KEY (track_id, kind, ref)
    );

    CREATE TABLE extras (
        track_id     TEXT NOT NULL,
        kind         TEXT NOT NULL,
        state        TEXT NOT NULL CHECK (state IN ('ready', 'missing', 'off')),
        reason       TEXT,
        bytes        INTEGER NOT NULL DEFAULT 0,
        updated_at   INTEGER NOT NULL,
        PRIMARY KEY (track_id, kind)
    );

    CREATE TABLE history (
        id           INTEGER PRIMARY KEY,
        track_id     TEXT NOT NULL,
        played_at    INTEGER NOT NULL,
        played_ms    INTEGER NOT NULL,
        manual       INTEGER NOT NULL,
        device       TEXT NOT NULL
    );
    CREATE INDEX history_by_track ON history(track_id, played_at);

    CREATE TABLE settings (
        key          TEXT PRIMARY KEY,
        value        TEXT NOT NULL
    );
    "#,
    // 2: background song info (lyrics first). `found = 0` remembers a miss so the
    // service isn't asked again until it is retried; errors are never stored.
    r#"
    CREATE TABLE enrichment (
        kind         TEXT NOT NULL,
        key          TEXT NOT NULL,
        found        INTEGER NOT NULL,
        json         TEXT,
        fetched_at   INTEGER NOT NULL,
        PRIMARY KEY (kind, key)
    );
    "#,
    // 3: dislikes, and online playlists kept in the library. `tracks` is a JSON list of
    // track IDs as last seen, so the playlist still opens offline.
    r#"
    CREATE TABLE dislikes (
        track_id     TEXT PRIMARY KEY,
        disliked_at  INTEGER NOT NULL
    );

    CREATE TABLE followed_playlists (
        id           TEXT PRIMARY KEY,
        json         TEXT NOT NULL,
        tracks       TEXT NOT NULL,
        followed_at  INTEGER NOT NULL
    );
    "#,
];

pub const LATEST: u32 = MIGRATIONS.len() as u32;
