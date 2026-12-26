-- The stores' icons of apps, kept so pages load them from here.
CREATE TABLE store_icon (
    package_name TEXT PRIMARY KEY,
    -- NULL when no store has one for it.
    file_key     TEXT,
    -- When to ask the stores again.
    check_at     INTEGER NOT NULL
);
