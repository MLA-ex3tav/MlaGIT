PRAGMA foreign_keys = ON;

CREATE TABLE projects (
    id             TEXT PRIMARY KEY,
    name           TEXT NOT NULL,
    path           TEXT NOT NULL UNIQUE,
    remote_url     TEXT,
    default_branch TEXT,
    github_owner   TEXT,
    github_repo    TEXT,
    github_id      INTEGER,
    created_at     TEXT NOT NULL,
    last_opened_at TEXT
);

CREATE TABLE providers (
    id               TEXT PRIMARY KEY,
    display_name     TEXT NOT NULL,
    enabled          INTEGER NOT NULL DEFAULT 0,
    token_ref        TEXT,
    account_label    TEXT,
    last_verified_at TEXT
);

CREATE TABLE provider_links (
    id             TEXT PRIMARY KEY,
    project_id     TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    provider_id    TEXT NOT NULL REFERENCES providers(id),
    external_id    TEXT NOT NULL,
    external_label TEXT,
    web_url        TEXT,
    auto_detected  INTEGER NOT NULL DEFAULT 1,
    config_json    TEXT,
    UNIQUE (project_id, provider_id, external_id)
);

CREATE TABLE deploy_status (
    provider_link_id TEXT PRIMARY KEY REFERENCES provider_links(id) ON DELETE CASCADE,
    state            TEXT NOT NULL,
    deploy_url       TEXT,
    commit_sha       TEXT,
    commit_message   TEXT,
    created_at       TEXT,
    checked_at       TEXT NOT NULL,
    payload_json     TEXT
);

CREATE TABLE http_cache (
    key        TEXT PRIMARY KEY,
    etag       TEXT,
    body       BLOB,
    fetched_at TEXT NOT NULL
);

CREATE TABLE rate_limits (
    scope     TEXT PRIMARY KEY,
    remaining INTEGER,
    reset_at  TEXT
);

CREATE TABLE settings (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE TABLE activity_log (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    at         TEXT NOT NULL,
    kind       TEXT NOT NULL,
    project_id TEXT,
    summary    TEXT NOT NULL
);

CREATE INDEX idx_provider_links_project ON provider_links (project_id);
CREATE INDEX idx_activity_project ON activity_log (project_id, at DESC);

INSERT INTO providers (id, display_name) VALUES
    ('vercel', 'Vercel'),
    ('firebase', 'Firebase Hosting'),
    ('netlify', 'Netlify'),
    ('cloudflare', 'Cloudflare Pages'),
    ('supabase', 'Supabase'),
    ('fly', 'Fly.io');
