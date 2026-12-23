CREATE TABLE IF NOT EXISTS samples (
    at INTEGER PRIMARY KEY,
    source TEXT NOT NULL,
    rx TEXT NOT NULL,
    tx TEXT NOT NULL,
    uptime INTEGER NOT NULL,
    running INTEGER NOT NULL,
    previous INTEGER,
    down TEXT,
    up TEXT,
    quality TEXT NOT NULL
);
PRAGMA user_version=1;
