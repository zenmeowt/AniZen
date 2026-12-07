CREATE TABLE IF NOT EXISTS library (
    id INTEGER PRIMARY KEY,
    title TEXT NOT NULL CHECK(length(title) BETWEEN 1 AND 300),
    url TEXT NOT NULL UNIQUE,
    favorite INTEGER NOT NULL DEFAULT 0 CHECK(favorite IN (0, 1)),
    watched INTEGER NOT NULL DEFAULT 0 CHECK(watched >= 0),
    last_opened INTEGER,
    created_at INTEGER NOT NULL DEFAULT (unixepoch())
);
CREATE INDEX IF NOT EXISTS library_recent ON library(last_opened DESC);

CREATE TABLE IF NOT EXISTS playback (
    media_key TEXT PRIMARY KEY,
    position REAL NOT NULL CHECK(position >= 0),
    duration REAL NOT NULL CHECK(duration >= 0),
    updated_at INTEGER NOT NULL
);
