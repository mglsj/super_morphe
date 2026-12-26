-- What GitHub says about a source's repository, for its details and the
-- warnings about abandoned ones. NULL until the first refresh.
ALTER TABLE patch_source ADD COLUMN description TEXT;
ALTER TABLE patch_source ADD COLUMN stars INTEGER;
ALTER TABLE patch_source ADD COLUMN archived INTEGER NOT NULL DEFAULT 0;
-- GitHub answers 404: deleted, or made private.
ALTER TABLE patch_source ADD COLUMN missing INTEGER NOT NULL DEFAULT 0;
ALTER TABLE patch_source ADD COLUMN pushed_at INTEGER;
ALTER TABLE patch_source ADD COLUMN released_at INTEGER;

-- Which of a source's apps to use. Apps without a row (new in a later
-- bundle, or never chosen) follow include_new_apps.
ALTER TABLE patch_source ADD COLUMN include_new_apps INTEGER NOT NULL DEFAULT 1;
CREATE TABLE source_app (
    source_id    INTEGER NOT NULL REFERENCES patch_source(id) ON DELETE CASCADE,
    package_name TEXT    NOT NULL,
    used         INTEGER NOT NULL,
    PRIMARY KEY (source_id, package_name)
);
