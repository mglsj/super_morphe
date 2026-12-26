-- A store can offer several builds of one version name, told apart by their
-- version codes (per CPU, for example). The old table kept only one of them,
-- so drop what it held and have the stores asked again.
DROP TABLE store_version;
CREATE TABLE store_version (
    app_id       INTEGER NOT NULL REFERENCES app(id) ON DELETE CASCADE,
    store        TEXT    NOT NULL,
    version      TEXT    NOT NULL,
    version_code INTEGER,
    seen_at      INTEGER NOT NULL,
    UNIQUE (app_id, store, version, version_code)
);
UPDATE app SET checked_at = NULL;
