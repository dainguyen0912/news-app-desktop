use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Source {
    pub id: String,
    pub name: String,
    pub url: String,
    pub enabled: bool,
    pub last_fetched_at: Option<String>,
    pub last_error: Option<String>,
    pub article_count: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Article {
    pub id: String,
    pub source_id: String,
    pub source_name: String,
    pub canonical_url: String,
    pub title_original: String,
    pub title_vi: Option<String>,
    pub excerpt_original: Option<String>,
    pub excerpt_vi: Option<String>,
    pub language: Option<String>,
    pub published_at: Option<String>,
    pub fetched_at: String,
    pub score: f64,
    pub saved: bool,
    pub hidden: bool,
    pub has_content: bool,
    pub content_original: Option<String>,
    pub content_vi: Option<String>,
    pub topic_names: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Topic {
    pub id: String,
    pub name: String,
    pub color: String,
    pub priority: i64,
    pub include_terms: Vec<String>,
    pub exclude_terms: Vec<String>,
    pub article_count: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Job {
    pub id: String,
    pub kind: String,
    pub status: String,
    pub attempts: i64,
    pub last_error: Option<String>,
    pub run_after: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Digest {
    pub id: String,
    pub title: String,
    pub summary: String,
    pub generated_at: String,
    pub article_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EventCluster {
    pub id: String,
    pub title: String,
    pub summary: Option<String>,
    pub started_at: String,
    pub article_ids: Vec<String>,
    pub source_names: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub refresh_minutes: u64,
    pub digest_hour: u32,
    pub timezone: String,
    pub translation_provider: String,
    pub translation_model: String,
    pub embedding_provider: String,
    pub embedding_model: String,
    pub summary_provider: String,
    pub summary_model: String,
    pub ollama_base_url: String,
    pub launch_at_login: bool,
    pub close_to_tray: bool,
    pub monthly_token_limit: i64,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            refresh_minutes: 15,
            digest_hour: 7,
            timezone: "Asia/Ho_Chi_Minh".into(),
            translation_provider: "ollama".into(),
            translation_model: "qwen3:8b".into(),
            embedding_provider: "ollama".into(),
            embedding_model: "nomic-embed-text".into(),
            summary_provider: "ollama".into(),
            summary_model: "qwen3:8b".into(),
            ollama_base_url: "http://127.0.0.1:11434".into(),
            launch_at_login: false,
            close_to_tray: true,
            monthly_token_limit: 2_000_000,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    pub unread: i64,
    pub saved: i64,
    pub sources_with_errors: i64,
    pub tokens_this_month: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Dashboard {
    pub articles: Vec<Article>,
    pub sources: Vec<Source>,
    pub topics: Vec<Topic>,
    pub jobs: Vec<Job>,
    pub latest_digest: Option<Digest>,
    pub clusters: Vec<EventCluster>,
    pub settings: AppSettings,
    pub stats: Stats,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddSourceInput {
    pub name: String,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveTopicInput {
    pub id: Option<String>,
    pub name: String,
    pub color: String,
    pub priority: i64,
    pub include_terms: Vec<String>,
    pub exclude_terms: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiSettingsInput {
    pub provider: String,
    pub api_key: Option<String>,
    pub base_url: Option<String>,
    pub model: String,
    pub purpose: String,
}

#[derive(Debug, Clone)]
pub struct NewArticle {
    pub source_id: String,
    pub canonical_url: String,
    pub title: String,
    pub excerpt: Option<String>,
    pub language: Option<String>,
    pub published_at: Option<String>,
    pub content_hash: String,
}

#[derive(Debug, Clone)]
pub struct ClaimedJob {
    pub id: String,
    pub kind: String,
    pub payload: serde_json::Value,
    pub attempts: i64,
    pub max_attempts: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncConfig {
    pub backend: String,
    pub endpoint: String,
    pub bucket: Option<String>,
    pub prefix: Option<String>,
    pub username: Option<String>,
    pub region: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncSetupInput {
    pub backend: String,
    pub endpoint: String,
    pub bucket: Option<String>,
    pub prefix: Option<String>,
    pub username: Option<String>,
    pub password: Option<String>,
    pub region: Option<String>,
    pub access_key: Option<String>,
    pub secret_key: Option<String>,
    pub passphrase: String,
}
