PRAGMA journal_mode = WAL;
PRAGMA foreign_keys = ON;

CREATE TABLE IF NOT EXISTS sources (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    url TEXT NOT NULL UNIQUE,
    enabled INTEGER NOT NULL DEFAULT 1,
    etag TEXT,
    last_modified TEXT,
    last_fetched_at TEXT,
    last_error TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS articles (
    id TEXT PRIMARY KEY,
    source_id TEXT NOT NULL REFERENCES sources(id) ON DELETE CASCADE,
    canonical_url TEXT NOT NULL UNIQUE,
    title_original TEXT NOT NULL,
    title_vi TEXT,
    excerpt_original TEXT,
    excerpt_vi TEXT,
    language TEXT,
    published_at TEXT,
    fetched_at TEXT NOT NULL,
    content_hash TEXT NOT NULL,
    score REAL NOT NULL DEFAULT 0,
    saved INTEGER NOT NULL DEFAULT 0,
    hidden INTEGER NOT NULL DEFAULT 0,
    read_at TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_articles_source ON articles(source_id);
CREATE INDEX IF NOT EXISTS idx_articles_published ON articles(published_at DESC);
CREATE INDEX IF NOT EXISTS idx_articles_score ON articles(score DESC);

CREATE TABLE IF NOT EXISTS article_contents (
    article_id TEXT PRIMARY KEY REFERENCES articles(id) ON DELETE CASCADE,
    original_html TEXT,
    original_text TEXT NOT NULL,
    translated_text TEXT,
    extracted_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS translations (
    id TEXT PRIMARY KEY,
    article_id TEXT NOT NULL REFERENCES articles(id) ON DELETE CASCADE,
    field TEXT NOT NULL,
    source_hash TEXT NOT NULL,
    source_language TEXT,
    target_language TEXT NOT NULL DEFAULT 'vi',
    provider TEXT NOT NULL,
    model TEXT NOT NULL,
    prompt_version TEXT NOT NULL,
    translated_text TEXT NOT NULL,
    created_at TEXT NOT NULL,
    UNIQUE(article_id, field, source_hash, target_language)
);

CREATE TABLE IF NOT EXISTS topics (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL UNIQUE,
    color TEXT NOT NULL DEFAULT '#d1664b',
    priority INTEGER NOT NULL DEFAULT 3 CHECK(priority BETWEEN 1 AND 5),
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    deleted_at TEXT
);

CREATE TABLE IF NOT EXISTS topic_terms (
    id TEXT PRIMARY KEY,
    topic_id TEXT NOT NULL REFERENCES topics(id) ON DELETE CASCADE,
    term TEXT NOT NULL,
    kind TEXT NOT NULL CHECK(kind IN ('include', 'exclude')),
    language TEXT,
    UNIQUE(topic_id, term, kind)
);

CREATE TABLE IF NOT EXISTS topic_matches (
    article_id TEXT NOT NULL REFERENCES articles(id) ON DELETE CASCADE,
    topic_id TEXT NOT NULL REFERENCES topics(id) ON DELETE CASCADE,
    keyword_score REAL NOT NULL DEFAULT 0,
    semantic_score REAL NOT NULL DEFAULT 0,
    final_score REAL NOT NULL DEFAULT 0,
    matched_at TEXT NOT NULL,
    PRIMARY KEY(article_id, topic_id)
);

CREATE TABLE IF NOT EXISTS interactions (
    id TEXT PRIMARY KEY,
    article_id TEXT NOT NULL REFERENCES articles(id) ON DELETE CASCADE,
    action TEXT NOT NULL CHECK(action IN ('save', 'hide', 'relevant', 'irrelevant', 'open')),
    value INTEGER NOT NULL DEFAULT 1,
    created_at TEXT NOT NULL,
    hlc TEXT NOT NULL,
    device_id TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS article_embeddings (
    article_id TEXT NOT NULL REFERENCES articles(id) ON DELETE CASCADE,
    model TEXT NOT NULL,
    dimensions INTEGER NOT NULL,
    embedding BLOB NOT NULL,
    created_at TEXT NOT NULL,
    PRIMARY KEY(article_id, model)
);

CREATE TABLE IF NOT EXISTS topic_embeddings (
    topic_id TEXT NOT NULL REFERENCES topics(id) ON DELETE CASCADE,
    model TEXT NOT NULL,
    dimensions INTEGER NOT NULL,
    embedding BLOB NOT NULL,
    created_at TEXT NOT NULL,
    PRIMARY KEY(topic_id, model)
);

CREATE TABLE IF NOT EXISTS event_clusters (
    id TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    summary TEXT,
    started_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS cluster_articles (
    cluster_id TEXT NOT NULL REFERENCES event_clusters(id) ON DELETE CASCADE,
    article_id TEXT NOT NULL REFERENCES articles(id) ON DELETE CASCADE,
    similarity REAL NOT NULL,
    PRIMARY KEY(cluster_id, article_id)
);

CREATE TABLE IF NOT EXISTS digests (
    id TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    summary TEXT NOT NULL,
    article_ids TEXT NOT NULL,
    generated_at TEXT NOT NULL,
    provider TEXT,
    model TEXT
);

CREATE TABLE IF NOT EXISTS jobs (
    id TEXT PRIMARY KEY,
    kind TEXT NOT NULL,
    payload TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'pending' CHECK(status IN ('pending', 'running', 'completed', 'failed')),
    attempts INTEGER NOT NULL DEFAULT 0,
    max_attempts INTEGER NOT NULL DEFAULT 5,
    run_after TEXT NOT NULL,
    locked_at TEXT,
    last_error TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_jobs_ready ON jobs(status, run_after);

CREATE TABLE IF NOT EXISTS ai_usage (
    id TEXT PRIMARY KEY,
    provider TEXT NOT NULL,
    model TEXT NOT NULL,
    purpose TEXT NOT NULL,
    input_tokens INTEGER NOT NULL DEFAULT 0,
    output_tokens INTEGER NOT NULL DEFAULT 0,
    estimated_cost REAL NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS sync_changes (
    id TEXT PRIMARY KEY,
    entity_type TEXT NOT NULL,
    entity_id TEXT NOT NULL,
    operation TEXT NOT NULL,
    payload TEXT NOT NULL,
    hlc TEXT NOT NULL,
    device_id TEXT NOT NULL,
    synced_at TEXT,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS sync_devices (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    last_hlc TEXT NOT NULL,
    last_seen_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL,
    syncable INTEGER NOT NULL DEFAULT 1,
    updated_at TEXT NOT NULL
);

CREATE VIRTUAL TABLE IF NOT EXISTS article_fts USING fts5(
    article_id UNINDEXED,
    title,
    excerpt,
    content,
    tokenize='unicode61 remove_diacritics 2'
);

INSERT OR IGNORE INTO settings(key, value, syncable, updated_at) VALUES
('refresh_minutes', '15', 1, datetime('now')),
('digest_hour', '7', 1, datetime('now')),
('timezone', 'Asia/Ho_Chi_Minh', 1, datetime('now')),
('translation_provider', 'ollama', 1, datetime('now')),
('translation_model', 'qwen3:8b', 1, datetime('now')),
('embedding_provider', 'ollama', 1, datetime('now')),
('embedding_model', 'nomic-embed-text', 1, datetime('now')),
('summary_provider', 'ollama', 1, datetime('now')),
('summary_model', 'qwen3:8b', 1, datetime('now')),
('ollama_base_url', 'http://127.0.0.1:11434', 0, datetime('now')),
('launch_at_login', 'false', 1, datetime('now')),
('close_to_tray', 'true', 1, datetime('now')),
('monthly_token_limit', '2000000', 1, datetime('now')),
('last_feed_sweep', '', 0, datetime('now')),
('last_digest_date', '', 0, datetime('now')),
('last_sync_at', '', 0, datetime('now'));
