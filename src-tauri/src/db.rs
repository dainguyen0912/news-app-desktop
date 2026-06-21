use crate::error::{AppError, AppResult};
use crate::models::{
    AppSettings, Article, ClaimedJob, Dashboard, Digest, EventCluster, Job, NewArticle, SaveTopicInput,
    Source, Stats, Topic,
};
use chrono::{Datelike, Utc};
use rusqlite::{params, Connection, OptionalExtension, Row, Transaction};
use serde_json::{json, Value};
use std::path::Path;
use std::sync::{Mutex, MutexGuard};
use uuid::Uuid;

pub struct Database {
    connection: Mutex<Connection>,
    device_id: String,
}

impl Database {
    pub fn open(path: &Path) -> AppResult<Self> {
        unsafe {
            rusqlite::ffi::sqlite3_auto_extension(Some(std::mem::transmute(
                sqlite_vec::sqlite3_vec_init as *const (),
            )));
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let connection = Connection::open(path)?;
        connection.busy_timeout(std::time::Duration::from_secs(5))?;
        connection.execute_batch(include_str!("../migrations/0001_init.sql"))?;
        connection.execute(
            "UPDATE jobs SET status='pending', locked_at=NULL, updated_at=?1 WHERE status='running'",
            [now()],
        )?;

        let device_id = connection
            .query_row("SELECT value FROM settings WHERE key='device_id'", [], |row| row.get(0))
            .optional()?
            .unwrap_or_else(|| Uuid::new_v4().to_string());
        connection.execute(
            "INSERT INTO settings(key,value,syncable,updated_at) VALUES('device_id',?1,0,?2)
             ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            params![device_id, now()],
        )?;

        Ok(Self { connection: Mutex::new(connection), device_id })
    }

    fn conn(&self) -> AppResult<MutexGuard<'_, Connection>> {
        self.connection.lock().map_err(|_| AppError::Other("database lock poisoned".into()))
    }

    pub fn device_id(&self) -> &str {
        &self.device_id
    }

    pub fn dashboard(&self) -> AppResult<Dashboard> {
        Ok(Dashboard {
            articles: self.list_articles(None, 200)?,
            sources: self.list_sources()?,
            topics: self.list_topics()?,
            jobs: self.list_jobs()?,
            latest_digest: self.latest_digest()?,
            clusters: self.list_clusters()?,
            settings: self.settings()?,
            stats: self.stats()?,
        })
    }

    pub fn settings(&self) -> AppResult<AppSettings> {
        let conn = self.conn()?;
        let get = |key: &str| -> Option<String> {
            conn.query_row("SELECT value FROM settings WHERE key=?1", [key], |row| row.get(0)).optional().ok().flatten()
        };
        let defaults = AppSettings::default();
        Ok(AppSettings {
            refresh_minutes: get("refresh_minutes").and_then(|v| v.parse().ok()).unwrap_or(defaults.refresh_minutes),
            digest_hour: get("digest_hour").and_then(|v| v.parse().ok()).unwrap_or(defaults.digest_hour),
            timezone: get("timezone").unwrap_or(defaults.timezone),
            translation_provider: get("translation_provider").unwrap_or(defaults.translation_provider),
            translation_model: get("translation_model").unwrap_or(defaults.translation_model),
            embedding_provider: get("embedding_provider").unwrap_or(defaults.embedding_provider),
            embedding_model: get("embedding_model").unwrap_or(defaults.embedding_model),
            summary_provider: get("summary_provider").unwrap_or(defaults.summary_provider),
            summary_model: get("summary_model").unwrap_or(defaults.summary_model),
            ollama_base_url: get("ollama_base_url").unwrap_or(defaults.ollama_base_url),
            launch_at_login: get("launch_at_login").and_then(|v| v.parse().ok()).unwrap_or(defaults.launch_at_login),
            close_to_tray: get("close_to_tray").and_then(|v| v.parse().ok()).unwrap_or(defaults.close_to_tray),
            monthly_token_limit: get("monthly_token_limit").and_then(|v| v.parse().ok()).unwrap_or(defaults.monthly_token_limit),
        })
    }

    pub fn save_settings(&self, settings: &AppSettings) -> AppResult<()> {
        let mut conn = self.conn()?;
        let tx = conn.transaction()?;
        let values = [
            ("refresh_minutes", settings.refresh_minutes.to_string(), true),
            ("digest_hour", settings.digest_hour.to_string(), true),
            ("timezone", settings.timezone.clone(), true),
            ("translation_provider", settings.translation_provider.clone(), true),
            ("translation_model", settings.translation_model.clone(), true),
            ("embedding_provider", settings.embedding_provider.clone(), true),
            ("embedding_model", settings.embedding_model.clone(), true),
            ("summary_provider", settings.summary_provider.clone(), true),
            ("summary_model", settings.summary_model.clone(), true),
            ("ollama_base_url", settings.ollama_base_url.clone(), false),
            ("launch_at_login", settings.launch_at_login.to_string(), true),
            ("close_to_tray", settings.close_to_tray.to_string(), true),
            ("monthly_token_limit", settings.monthly_token_limit.to_string(), true),
        ];
        for (key, value, syncable) in values {
            set_setting_tx(&tx, key, &value, syncable)?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn set_setting(&self, key: &str, value: &str, syncable: bool) -> AppResult<()> {
        self.conn()?.execute(
            "INSERT INTO settings(key,value,syncable,updated_at) VALUES(?1,?2,?3,?4)
             ON CONFLICT(key) DO UPDATE SET value=excluded.value,syncable=excluded.syncable,updated_at=excluded.updated_at",
            params![key, value, syncable, now()],
        )?;
        Ok(())
    }

    pub fn get_setting(&self, key: &str) -> AppResult<Option<String>> {
        Ok(self.conn()?.query_row("SELECT value FROM settings WHERE key=?1", [key], |row| row.get(0)).optional()?)
    }

    pub fn list_sources(&self) -> AppResult<Vec<Source>> {
        let conn = self.conn()?;
        let mut statement = conn.prepare(
            "SELECT s.id,s.name,s.url,s.enabled,s.last_fetched_at,s.last_error,COUNT(a.id)
             FROM sources s LEFT JOIN articles a ON a.source_id=s.id
             GROUP BY s.id ORDER BY s.name COLLATE NOCASE",
        )?;
        let rows = statement.query_map([], |row| Ok(Source {
            id: row.get(0)?, name: row.get(1)?, url: row.get(2)?, enabled: row.get::<_, i64>(3)? != 0,
            last_fetched_at: row.get(4)?, last_error: row.get(5)?, article_count: row.get(6)?,
        }))?;
        collect_rows(rows)
    }

    pub fn add_source(&self, name: &str, url: &str) -> AppResult<String> {
        let id = Uuid::new_v4().to_string();
        let timestamp = now();
        self.conn()?.execute(
            "INSERT INTO sources(id,name,url,created_at,updated_at) VALUES(?1,?2,?3,?4,?4)",
            params![id, name.trim(), url.trim(), timestamp],
        )?;
        self.enqueue("refresh_source", json!({"sourceId": id}), None)?;
        self.record_sync_change("source", &id, "upsert", json!({"id":id,"name":name,"url":url}))?;
        Ok(id)
    }

    pub fn remove_source(&self, id: &str) -> AppResult<()> {
        self.conn()?.execute("DELETE FROM sources WHERE id=?1", [id])?;
        self.record_sync_change("source", id, "delete", json!({"id":id}))?;
        Ok(())
    }

    pub fn source_by_id(&self, id: &str) -> AppResult<Option<(String, String, Option<String>, Option<String>)>> {
        Ok(self.conn()?.query_row(
            "SELECT name,url,etag,last_modified FROM sources WHERE id=?1 AND enabled=1", [id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        ).optional()?)
    }

    pub fn source_ids(&self) -> AppResult<Vec<String>> {
        let conn = self.conn()?;
        let mut statement = conn.prepare("SELECT id FROM sources WHERE enabled=1 ORDER BY last_fetched_at IS NOT NULL,last_fetched_at")?;
        let rows = statement.query_map([], |row| row.get::<_,String>(0))?;
        let result = collect_rows(rows);
        result
    }

    pub fn update_source_fetch(&self, id: &str, etag: Option<&str>, modified: Option<&str>, error: Option<&str>) -> AppResult<()> {
        self.conn()?.execute(
            "UPDATE sources SET etag=COALESCE(?2,etag),last_modified=COALESCE(?3,last_modified),last_fetched_at=?4,last_error=?5,updated_at=?4 WHERE id=?1",
            params![id, etag, modified, now(), error],
        )?;
        Ok(())
    }

    pub fn insert_article(&self, article: &NewArticle) -> AppResult<Option<String>> {
        let id = Uuid::new_v4().to_string();
        let timestamp = now();
        let conn = self.conn()?;
        let changed = conn.execute(
            "INSERT OR IGNORE INTO articles(id,source_id,canonical_url,title_original,excerpt_original,language,published_at,fetched_at,content_hash,created_at,updated_at)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?8,?8)",
            params![id, article.source_id, article.canonical_url, article.title, article.excerpt,
                article.language, article.published_at, timestamp, article.content_hash],
        )?;
        if changed == 0 { return Ok(None); }
        conn.execute(
            "INSERT INTO article_fts(article_id,title,excerpt,content) VALUES(?1,?2,?3,'')",
            params![id, article.title, article.excerpt],
        )?;
        drop(conn);
        self.enqueue("translate_metadata", json!({"articleId": id}), None)?;
        self.enqueue("embed_article", json!({"articleId": id}), None)?;
        self.match_article_keywords(&id)?;
        Ok(Some(id))
    }

    pub fn list_articles(&self, search: Option<&str>, limit: usize) -> AppResult<Vec<Article>> {
        let conn = self.conn()?;
        let (sql, query_value) = if let Some(query) = search {
            (
                "SELECT a.id,a.source_id,s.name,a.canonical_url,a.title_original,a.title_vi,a.excerpt_original,a.excerpt_vi,a.language,
                        a.published_at,a.fetched_at,a.score,a.saved,a.hidden,ac.article_id IS NOT NULL,ac.original_text,ac.translated_text,
                        COALESCE(GROUP_CONCAT(DISTINCT t.name),'')
                 FROM article_fts f JOIN articles a ON a.id=f.article_id JOIN sources s ON s.id=a.source_id
                 LEFT JOIN article_contents ac ON ac.article_id=a.id LEFT JOIN topic_matches tm ON tm.article_id=a.id
                 LEFT JOIN topics t ON t.id=tm.topic_id AND t.deleted_at IS NULL
                 WHERE article_fts MATCH ?1 AND a.hidden=0 GROUP BY a.id ORDER BY bm25(article_fts),a.score DESC LIMIT ?2",
                Some(query.to_owned()),
            )
        } else {
            (
                "SELECT a.id,a.source_id,s.name,a.canonical_url,a.title_original,a.title_vi,a.excerpt_original,a.excerpt_vi,a.language,
                        a.published_at,a.fetched_at,a.score,a.saved,a.hidden,ac.article_id IS NOT NULL,ac.original_text,ac.translated_text,
                        COALESCE(GROUP_CONCAT(DISTINCT t.name),'')
                 FROM articles a JOIN sources s ON s.id=a.source_id LEFT JOIN article_contents ac ON ac.article_id=a.id
                 LEFT JOIN topic_matches tm ON tm.article_id=a.id LEFT JOIN topics t ON t.id=tm.topic_id AND t.deleted_at IS NULL
                 WHERE a.hidden=0 GROUP BY a.id ORDER BY a.score DESC,COALESCE(a.published_at,a.fetched_at) DESC LIMIT ?1",
                None,
            )
        };
        let mut statement = conn.prepare(sql)?;
        let rows = if let Some(query) = query_value {
            statement.query_map(params![query, limit as i64], article_from_row)?
        } else {
            statement.query_map([limit as i64], article_from_row)?
        };
        collect_rows(rows)
    }

    pub fn article_by_id(&self, id: &str) -> AppResult<Option<Article>> {
        let conn = self.conn()?;
        Ok(conn.query_row(
            "SELECT a.id,a.source_id,s.name,a.canonical_url,a.title_original,a.title_vi,a.excerpt_original,a.excerpt_vi,a.language,
                    a.published_at,a.fetched_at,a.score,a.saved,a.hidden,ac.article_id IS NOT NULL,ac.original_text,ac.translated_text,
                    COALESCE(GROUP_CONCAT(DISTINCT t.name),'')
             FROM articles a JOIN sources s ON s.id=a.source_id LEFT JOIN article_contents ac ON ac.article_id=a.id
             LEFT JOIN topic_matches tm ON tm.article_id=a.id LEFT JOIN topics t ON t.id=tm.topic_id AND t.deleted_at IS NULL
             WHERE a.id=?1 GROUP BY a.id",
            [id], article_from_row,
        ).optional()?)
    }

    pub fn save_content(&self, article_id: &str, html: &str, text: &str) -> AppResult<()> {
        let timestamp = now();
        let conn = self.conn()?;
        conn.execute(
            "INSERT INTO article_contents(article_id,original_html,original_text,extracted_at,updated_at) VALUES(?1,?2,?3,?4,?4)
             ON CONFLICT(article_id) DO UPDATE SET original_html=excluded.original_html,original_text=excluded.original_text,updated_at=excluded.updated_at",
            params![article_id, html, text, timestamp],
        )?;
        conn.execute("UPDATE article_fts SET content=?2 WHERE article_id=?1", params![article_id, text])?;
        Ok(())
    }

    pub fn save_translation(&self, article_id: &str, field: &str, source_hash: &str, language: Option<&str>, provider: &str, model: &str, text: &str) -> AppResult<()> {
        let conn = self.conn()?;
        conn.execute(
            "INSERT OR REPLACE INTO translations(id,article_id,field,source_hash,source_language,provider,model,prompt_version,translated_text,created_at)
             VALUES(?1,?2,?3,?4,?5,?6,?7,'v1',?8,?9)",
            params![Uuid::new_v4().to_string(), article_id, field, source_hash, language, provider, model, text, now()],
        )?;
        match field {
            "title" => { conn.execute("UPDATE articles SET title_vi=?2,updated_at=?3 WHERE id=?1", params![article_id,text,now()])?; }
            "excerpt" => { conn.execute("UPDATE articles SET excerpt_vi=?2,updated_at=?3 WHERE id=?1", params![article_id,text,now()])?; }
            "content" => { conn.execute("UPDATE article_contents SET translated_text=?2,updated_at=?3 WHERE article_id=?1", params![article_id,text,now()])?; }
            _ => return Err(AppError::InvalidInput(format!("unknown translation field: {field}"))),
        };
        Ok(())
    }

    pub fn article_texts(&self, article_id: &str) -> AppResult<Option<(String, Option<String>, Option<String>, Option<String>, Option<String>)>> {
        Ok(self.conn()?.query_row(
            "SELECT title_original,excerpt_original,language,ac.original_text,ac.translated_text FROM articles a LEFT JOIN article_contents ac ON ac.article_id=a.id WHERE a.id=?1",
            [article_id], |row| Ok((row.get(0)?,row.get(1)?,row.get(2)?,row.get(3)?,row.get(4)?)),
        ).optional()?)
    }

    pub fn save_embedding(&self, article_id: &str, model: &str, embedding: &[f32]) -> AppResult<()> {
        let normalized = normalize(embedding);
        let bytes = normalized.iter().flat_map(|value| value.to_le_bytes()).collect::<Vec<_>>();
        let conn = self.conn()?;
        conn.execute(
            "INSERT OR REPLACE INTO article_embeddings(article_id,model,dimensions,embedding,created_at) VALUES(?1,?2,?3,?4,?5)",
            params![article_id, model, normalized.len() as i64, bytes, now()],
        )?;
        let table = vector_table(model, normalized.len());
        conn.execute_batch(&format!(
            "CREATE VIRTUAL TABLE IF NOT EXISTS {table} USING vec0(article_id TEXT PRIMARY KEY, embedding float[{}]);",
            normalized.len()
        ))?;
        conn.execute(
            &format!("INSERT OR REPLACE INTO {table}(article_id,embedding) VALUES(?1,?2)"),
            params![article_id, serde_json::to_string(&normalized)?],
        )?;
        let mut statement=conn.prepare(&format!("SELECT article_id,distance FROM {table} WHERE embedding MATCH ?1 AND k=4 ORDER BY distance"))?;
        let neighbours=collect_rows(statement.query_map([serde_json::to_string(&normalized)?],|row|Ok((row.get::<_,String>(0)?,row.get::<_,f64>(1)?)))?)?;
        drop(statement);
        if let Some((neighbour,distance))=neighbours.into_iter().filter(|(id,_)|id!=article_id).find(|(_,distance)|(1.0-(distance*distance/2.0))>=0.82) {
            let existing=conn.query_row("SELECT cluster_id FROM cluster_articles WHERE article_id=?1 LIMIT 1",[&neighbour],|row|row.get::<_,String>(0)).optional()?;
            let cluster_id=if let Some(id)=existing{id}else{
                let id=Uuid::new_v4().to_string();
                let title:String=conn.query_row("SELECT COALESCE(title_vi,title_original) FROM articles WHERE id=?1",[&neighbour],|row|row.get(0))?;
                conn.execute("INSERT INTO event_clusters(id,title,started_at,updated_at) VALUES(?1,?2,?3,?3)",params![id,title,now()])?;
                conn.execute("INSERT OR IGNORE INTO cluster_articles(cluster_id,article_id,similarity) VALUES(?1,?2,1)",params![id,neighbour])?;
                id
            };
            let similarity=(1.0-(distance*distance/2.0)).clamp(0.0,1.0);
            conn.execute("INSERT OR REPLACE INTO cluster_articles(cluster_id,article_id,similarity) VALUES(?1,?2,?3)",params![cluster_id,article_id,similarity])?;
            conn.execute("UPDATE event_clusters SET updated_at=?2 WHERE id=?1",params![cluster_id,now()])?;
        }
        Ok(())
    }

    pub fn save_topic_embedding(&self, topic_id: &str, model: &str, embedding: &[f32]) -> AppResult<()> {
        let normalized = normalize(embedding);
        let bytes = normalized.iter().flat_map(|value| value.to_le_bytes()).collect::<Vec<_>>();
        let conn = self.conn()?;
        conn.execute(
            "INSERT OR REPLACE INTO topic_embeddings(topic_id,model,dimensions,embedding,created_at) VALUES(?1,?2,?3,?4,?5)",
            params![topic_id,model,normalized.len() as i64,bytes,now()],
        )?;
        let table = vector_table(model, normalized.len());
        conn.execute_batch(&format!(
            "CREATE VIRTUAL TABLE IF NOT EXISTS {table} USING vec0(article_id TEXT PRIMARY KEY, embedding float[{}]);",
            normalized.len()
        ))?;
        let mut statement = conn.prepare(&format!(
            "SELECT article_id,distance FROM {table} WHERE embedding MATCH ?1 AND k=500 ORDER BY distance"
        ))?;
        let matches = collect_rows(statement.query_map(
            [serde_json::to_string(&normalized)?],
            |row| Ok((row.get::<_,String>(0)?,row.get::<_,f64>(1)?)),
        )?)?;
        drop(statement);
        for (article_id, distance) in matches {
            let similarity = (1.0 - (distance * distance / 2.0)).clamp(0.0, 1.0);
            if similarity >= 0.55 {
                conn.execute(
                    "INSERT INTO topic_matches(article_id,topic_id,semantic_score,final_score,matched_at)
                     VALUES(?1,?2,?3,?3,?4)
                     ON CONFLICT(article_id,topic_id) DO UPDATE SET semantic_score=?3,final_score=keyword_score+(?3*5),matched_at=?4",
                    params![article_id,topic_id,similarity,now()],
                )?;
                conn.execute(
                    "UPDATE articles SET score=(SELECT COALESCE(SUM(final_score),0) FROM topic_matches WHERE article_id=?1) WHERE id=?1",
                    [&article_id],
                )?;
            }
        }
        Ok(())
    }

    pub fn topic_embedding_text(&self, topic_id: &str) -> AppResult<Option<String>> {
        let conn = self.conn()?;
        let topic = conn.query_row("SELECT name FROM topics WHERE id=?1 AND deleted_at IS NULL", [topic_id], |row| row.get::<_,String>(0)).optional()?;
        let Some(name) = topic else { return Ok(None); };
        let mut statement = conn.prepare("SELECT term FROM topic_terms WHERE topic_id=?1 AND kind='include' ORDER BY term")?;
        let terms: Vec<String> = collect_rows(statement.query_map([topic_id], |row| row.get(0))?)?;
        Ok(Some(format!("{name}: {}", terms.join(", "))))
    }

    pub fn topic_ids(&self) -> AppResult<Vec<String>> {
        let conn = self.conn()?;
        let mut statement = conn.prepare("SELECT id FROM topics WHERE deleted_at IS NULL")?;
        let rows = statement.query_map([], |row| row.get::<_,String>(0))?;
        let result = collect_rows(rows);
        result
    }

    pub fn list_topics(&self) -> AppResult<Vec<Topic>> {
        let conn = self.conn()?;
        let mut statement = conn.prepare(
            "SELECT t.id,t.name,t.color,t.priority,COUNT(DISTINCT tm.article_id) FROM topics t
             LEFT JOIN topic_matches tm ON tm.topic_id=t.id WHERE t.deleted_at IS NULL GROUP BY t.id ORDER BY t.priority DESC,t.name",
        )?;
        let bases = collect_rows(statement.query_map([], |row| Ok((
            row.get::<_,String>(0)?,row.get::<_,String>(1)?,row.get::<_,String>(2)?,row.get::<_,i64>(3)?,row.get::<_,i64>(4)?
        )))?)?;
        let mut topics = Vec::with_capacity(bases.len());
        for (id,name,color,priority,article_count) in bases {
            let mut terms = conn.prepare("SELECT term,kind FROM topic_terms WHERE topic_id=?1 ORDER BY term")?;
            let pairs = collect_rows(terms.query_map([&id], |row| Ok((row.get::<_,String>(0)?,row.get::<_,String>(1)?)))?)?;
            topics.push(Topic {
                id, name, color, priority, article_count,
                include_terms: pairs.iter().filter(|(_,kind)| kind=="include").map(|(term,_)| term.clone()).collect(),
                exclude_terms: pairs.iter().filter(|(_,kind)| kind=="exclude").map(|(term,_)| term.clone()).collect(),
            });
        }
        Ok(topics)
    }

    pub fn save_topic(&self, input: &SaveTopicInput) -> AppResult<String> {
        let id = input.id.clone().unwrap_or_else(|| Uuid::new_v4().to_string());
        let timestamp = now();
        let mut conn = self.conn()?;
        let tx = conn.transaction()?;
        tx.execute(
            "INSERT INTO topics(id,name,color,priority,created_at,updated_at) VALUES(?1,?2,?3,?4,?5,?5)
             ON CONFLICT(id) DO UPDATE SET name=excluded.name,color=excluded.color,priority=excluded.priority,updated_at=excluded.updated_at,deleted_at=NULL",
            params![id,input.name.trim(),input.color,input.priority.clamp(1,5),timestamp],
        )?;
        tx.execute("DELETE FROM topic_terms WHERE topic_id=?1", [&id])?;
        for (kind, terms) in [("include", &input.include_terms), ("exclude", &input.exclude_terms)] {
            for term in terms.iter().map(|term| term.trim()).filter(|term| !term.is_empty()) {
                tx.execute("INSERT OR IGNORE INTO topic_terms(id,topic_id,term,kind) VALUES(?1,?2,?3,?4)", params![Uuid::new_v4().to_string(),id,term,kind])?;
            }
        }
        tx.commit()?;
        drop(conn);
        self.record_sync_change("topic", &id, "upsert", serde_json::to_value(input)?)?;
        self.rematch_all_articles()?;
        self.enqueue("embed_topic", json!({"topicId":id}), None)?;
        Ok(id)
    }

    pub fn remove_topic(&self, id: &str) -> AppResult<()> {
        self.conn()?.execute("UPDATE topics SET deleted_at=?2,updated_at=?2 WHERE id=?1", params![id,now()])?;
        self.record_sync_change("topic", id, "delete", json!({"id":id}))?;
        Ok(())
    }

    pub fn record_interaction(&self, article_id: &str, action: &str) -> AppResult<()> {
        let conn = self.conn()?;
        let timestamp = now();
        match action {
            "save" => { conn.execute("UPDATE articles SET saved=1-saved,updated_at=?2 WHERE id=?1", params![article_id,timestamp])?; }
            "hide" => { conn.execute("UPDATE articles SET hidden=1,updated_at=?2 WHERE id=?1", params![article_id,timestamp])?; }
            "relevant" => { conn.execute("UPDATE articles SET score=score+2,updated_at=?2 WHERE id=?1", params![article_id,timestamp])?; }
            "irrelevant" => { conn.execute("UPDATE articles SET score=score-3,updated_at=?2 WHERE id=?1", params![article_id,timestamp])?; }
            "open" => { conn.execute("UPDATE articles SET read_at=?2,updated_at=?2 WHERE id=?1", params![article_id,timestamp])?; }
            _ => return Err(AppError::InvalidInput(format!("unknown interaction: {action}"))),
        };
        let value:i64=match action {"save"=>conn.query_row("SELECT saved FROM articles WHERE id=?1",[article_id],|row|row.get(0))?,"hide"=>1,_=>1};
        let hlc = self.hlc();
        conn.execute(
            "INSERT INTO interactions(id,article_id,action,value,created_at,hlc,device_id) VALUES(?1,?2,?3,?4,?5,?6,?7)",
            params![Uuid::new_v4().to_string(),article_id,action,value,timestamp,hlc,self.device_id],
        )?;
        drop(conn);
        self.record_sync_change("interaction", article_id, action, json!({"articleId":article_id,"action":action,"value":value}))?;
        Ok(())
    }

    pub fn enqueue(&self, kind: &str, payload: Value, run_after: Option<String>) -> AppResult<String> {
        let id = Uuid::new_v4().to_string();
        let timestamp = now();
        self.conn()?.execute(
            "INSERT INTO jobs(id,kind,payload,run_after,created_at,updated_at) VALUES(?1,?2,?3,?4,?5,?5)",
            params![id,kind,payload.to_string(),run_after.unwrap_or_else(|| timestamp.clone()),timestamp],
        )?;
        Ok(id)
    }

    pub fn claim_next_job(&self) -> AppResult<Option<ClaimedJob>> {
        let mut conn = self.conn()?;
        let tx = conn.transaction()?;
        let candidate = tx.query_row(
            "SELECT id,kind,payload,attempts,max_attempts FROM jobs WHERE status='pending' AND run_after<=?1 ORDER BY run_after,created_at LIMIT 1",
            [now()], |row| Ok((row.get::<_,String>(0)?,row.get::<_,String>(1)?,row.get::<_,String>(2)?,row.get::<_,i64>(3)?,row.get::<_,i64>(4)?)),
        ).optional()?;
        let Some((id,kind,payload,attempts,max_attempts)) = candidate else { tx.commit()?; return Ok(None); };
        tx.execute("UPDATE jobs SET status='running',locked_at=?2,updated_at=?2 WHERE id=?1", params![id,now()])?;
        tx.commit()?;
        Ok(Some(ClaimedJob { id,kind,payload:serde_json::from_str(&payload)?,attempts,max_attempts }))
    }

    pub fn complete_job(&self, id: &str) -> AppResult<()> {
        self.conn()?.execute("UPDATE jobs SET status='completed',updated_at=?2,locked_at=NULL WHERE id=?1", params![id,now()])?;
        Ok(())
    }

    pub fn fail_job(&self, job: &ClaimedJob, message: &str) -> AppResult<()> {
        let attempts = job.attempts + 1;
        let final_failure = attempts >= job.max_attempts;
        let delay_minutes = 2_i64.pow(attempts.min(6) as u32);
        let run_after = (Utc::now() + chrono::Duration::minutes(delay_minutes)).to_rfc3339();
        self.conn()?.execute(
            "UPDATE jobs SET status=?2,attempts=?3,last_error=?4,run_after=?5,locked_at=NULL,updated_at=?6 WHERE id=?1",
            params![job.id,if final_failure {"failed"} else {"pending"},attempts,message,run_after,now()],
        )?;
        Ok(())
    }

    pub fn retry_job(&self, id: &str) -> AppResult<()> {
        self.conn()?.execute("UPDATE jobs SET status='pending',attempts=0,last_error=NULL,run_after=?2,updated_at=?2 WHERE id=?1", params![id,now()])?;
        Ok(())
    }

    pub fn list_jobs(&self) -> AppResult<Vec<Job>> {
        let conn = self.conn()?;
        let mut statement = conn.prepare(
            "SELECT id,kind,status,attempts,last_error,run_after,created_at FROM jobs WHERE status!='completed' OR updated_at>=datetime('now','-1 day') ORDER BY CASE status WHEN 'failed' THEN 0 WHEN 'running' THEN 1 WHEN 'pending' THEN 2 ELSE 3 END,created_at DESC LIMIT 100",
        )?;
        let rows = statement.query_map([], |row| Ok(Job { id:row.get(0)?,kind:row.get(1)?,status:row.get(2)?,attempts:row.get(3)?,last_error:row.get(4)?,run_after:row.get(5)?,created_at:row.get(6)? }))?;
        let result = collect_rows(rows);
        result
    }

    pub fn create_digest(&self, title: &str, summary: &str, article_ids: &[String], provider: Option<&str>, model: Option<&str>) -> AppResult<String> {
        let id = Uuid::new_v4().to_string();
        let timestamp = now();
        self.conn()?.execute(
            "INSERT INTO digests(id,title,summary,article_ids,generated_at,provider,model) VALUES(?1,?2,?3,?4,?5,?6,?7)",
            params![id,title,summary,serde_json::to_string(article_ids)?,timestamp,provider,model],
        )?;
        self.set_setting("last_digest_date", &Utc::now().date_naive().to_string(), false)?;
        self.record_sync_change("digest", &id, "upsert", json!({"id":id,"title":title,"summary":summary,"articleIds":article_ids,"generatedAt":timestamp}))?;
        Ok(id)
    }

    pub fn latest_digest(&self) -> AppResult<Option<Digest>> {
        let conn = self.conn()?;
        let value = conn.query_row(
            "SELECT id,title,summary,generated_at,article_ids FROM digests ORDER BY generated_at DESC LIMIT 1", [],
            |row| Ok((row.get::<_,String>(0)?,row.get::<_,String>(1)?,row.get::<_,String>(2)?,row.get::<_,String>(3)?,row.get::<_,String>(4)?)),
        ).optional()?;
        value.map(|(id,title,summary,generated_at,ids)| Ok(Digest { id,title,summary,generated_at,article_ids:serde_json::from_str(&ids)? })).transpose()
    }

    pub fn list_clusters(&self) -> AppResult<Vec<EventCluster>> {
        let conn=self.conn()?;
        let mut statement=conn.prepare("SELECT c.id,c.title,c.summary,c.started_at,GROUP_CONCAT(a.id),GROUP_CONCAT(DISTINCT s.name) FROM event_clusters c JOIN cluster_articles ca ON ca.cluster_id=c.id JOIN articles a ON a.id=ca.article_id JOIN sources s ON s.id=a.source_id WHERE c.updated_at>=datetime('now','-7 days') GROUP BY c.id HAVING COUNT(a.id)>=2 ORDER BY c.updated_at DESC LIMIT 50")?;
        let rows=statement.query_map([],|row|{let ids:String=row.get(4)?;let sources:String=row.get(5)?;Ok(EventCluster{id:row.get(0)?,title:row.get(1)?,summary:row.get(2)?,started_at:row.get(3)?,article_ids:ids.split(',').map(ToOwned::to_owned).collect(),source_names:sources.split(',').map(ToOwned::to_owned).collect()})})?;
        let result=collect_rows(rows);result
    }

    pub fn digest_candidates(&self, limit: usize) -> AppResult<Vec<Article>> {
        self.list_articles(None, limit)
    }

    pub fn record_ai_usage(&self, provider: &str, model: &str, purpose: &str, input: i64, output: i64) -> AppResult<()> {
        self.conn()?.execute(
            "INSERT INTO ai_usage(id,provider,model,purpose,input_tokens,output_tokens,created_at) VALUES(?1,?2,?3,?4,?5,?6,?7)",
            params![Uuid::new_v4().to_string(),provider,model,purpose,input,output,now()],
        )?;
        Ok(())
    }

    pub fn ensure_ai_budget(&self) -> AppResult<()> {
        let limit=self.settings()?.monthly_token_limit;
        if limit<=0{return Ok(());}
        let month=format!("{:04}-{:02}",Utc::now().year(),Utc::now().month());
        let used:i64=self.conn()?.query_row("SELECT COALESCE(SUM(input_tokens+output_tokens),0) FROM ai_usage WHERE substr(created_at,1,7)=?1",[month],|row|row.get(0))?;
        if used>=limit{return Err(AppError::Ai(format!("monthly token limit reached ({used}/{limit})")));}
        Ok(())
    }

    pub fn sync_snapshot(&self) -> AppResult<Value> {
        let conn = self.conn()?;
        let settings = query_json_rows(&conn, "SELECT key,value,updated_at FROM settings WHERE syncable=1", |row| json!({"key":row.get::<_,String>(0).unwrap_or_default(),"value":row.get::<_,String>(1).unwrap_or_default(),"updatedAt":row.get::<_,String>(2).unwrap_or_default()}))?;
        let sources = query_json_rows(&conn, "SELECT id,name,url,enabled,updated_at FROM sources", |row| json!({"id":row.get::<_,String>(0).unwrap_or_default(),"name":row.get::<_,String>(1).unwrap_or_default(),"url":row.get::<_,String>(2).unwrap_or_default(),"enabled":row.get::<_,i64>(3).unwrap_or(1),"updatedAt":row.get::<_,String>(4).unwrap_or_default()}))?;
        let topics = query_json_rows(&conn, "SELECT id,name,color,priority,updated_at,deleted_at FROM topics", |row| json!({"id":row.get::<_,String>(0).unwrap_or_default(),"name":row.get::<_,String>(1).unwrap_or_default(),"color":row.get::<_,String>(2).unwrap_or_default(),"priority":row.get::<_,i64>(3).unwrap_or(3),"updatedAt":row.get::<_,String>(4).unwrap_or_default(),"deletedAt":row.get::<_,Option<String>>(5).unwrap_or_default()}))?;
        let changes = query_json_rows(&conn, "SELECT id,entity_type,entity_id,operation,payload,hlc,device_id,created_at FROM sync_changes", |row| json!({"id":row.get::<_,String>(0).unwrap_or_default(),"entityType":row.get::<_,String>(1).unwrap_or_default(),"entityId":row.get::<_,String>(2).unwrap_or_default(),"operation":row.get::<_,String>(3).unwrap_or_default(),"payload":row.get::<_,String>(4).unwrap_or_default(),"hlc":row.get::<_,String>(5).unwrap_or_default(),"deviceId":row.get::<_,String>(6).unwrap_or_default(),"createdAt":row.get::<_,String>(7).unwrap_or_default()}))?;
        let saved_articles = query_json_rows(&conn, "SELECT a.id,a.canonical_url,a.title_original,a.title_vi,a.excerpt_original,a.excerpt_vi,a.language,a.published_at,a.fetched_at,a.content_hash,a.updated_at,s.id,s.name,s.url,ac.original_html,ac.original_text,ac.translated_text,ac.updated_at FROM articles a JOIN sources s ON s.id=a.source_id LEFT JOIN article_contents ac ON ac.article_id=a.id WHERE a.saved=1", |row| json!({"id":row.get::<_,String>(0).unwrap_or_default(),"canonicalUrl":row.get::<_,String>(1).unwrap_or_default(),"titleOriginal":row.get::<_,String>(2).unwrap_or_default(),"titleVi":row.get::<_,Option<String>>(3).unwrap_or_default(),"excerptOriginal":row.get::<_,Option<String>>(4).unwrap_or_default(),"excerptVi":row.get::<_,Option<String>>(5).unwrap_or_default(),"language":row.get::<_,Option<String>>(6).unwrap_or_default(),"publishedAt":row.get::<_,Option<String>>(7).unwrap_or_default(),"fetchedAt":row.get::<_,String>(8).unwrap_or_default(),"contentHash":row.get::<_,String>(9).unwrap_or_default(),"updatedAt":row.get::<_,String>(10).unwrap_or_default(),"sourceId":row.get::<_,String>(11).unwrap_or_default(),"sourceName":row.get::<_,String>(12).unwrap_or_default(),"sourceUrl":row.get::<_,String>(13).unwrap_or_default(),"originalHtml":row.get::<_,Option<String>>(14).unwrap_or_default(),"originalText":row.get::<_,Option<String>>(15).unwrap_or_default(),"translatedText":row.get::<_,Option<String>>(16).unwrap_or_default(),"contentUpdatedAt":row.get::<_,Option<String>>(17).unwrap_or_default()}))?;
        Ok(json!({"version":1,"deviceId":self.device_id,"generatedAt":now(),"settings":settings,"sources":sources,"topics":topics,"savedArticles":saved_articles,"changes":changes}))
    }

    pub fn merge_sync_snapshot(&self, snapshot: &Value) -> AppResult<usize> {
        use std::collections::HashMap;
        let mut applied = 0;
        let changes = snapshot.get("changes").and_then(Value::as_array).cloned().unwrap_or_default();
        let mut sorted = changes;
        sorted.sort_by(|a,b| a.get("hlc").and_then(Value::as_str).cmp(&b.get("hlc").and_then(Value::as_str)));
        let mut conn = self.conn()?;
        let tx = conn.transaction()?;
        for setting in snapshot.get("settings").and_then(Value::as_array).into_iter().flatten() {
            if let (Some(key),Some(value),Some(updated_at))=(setting.get("key").and_then(Value::as_str),setting.get("value").and_then(Value::as_str),setting.get("updatedAt").and_then(Value::as_str)) {
                tx.execute("INSERT INTO settings(key,value,syncable,updated_at) VALUES(?1,?2,1,?3) ON CONFLICT(key) DO UPDATE SET value=excluded.value,updated_at=excluded.updated_at WHERE excluded.updated_at>settings.updated_at",params![key,value,updated_at])?;
            }
        }
        for source in snapshot.get("sources").and_then(Value::as_array).into_iter().flatten() {
            if let (Some(id),Some(name),Some(url),Some(updated_at))=(source.get("id").and_then(Value::as_str),source.get("name").and_then(Value::as_str),source.get("url").and_then(Value::as_str),source.get("updatedAt").and_then(Value::as_str)) {
                tx.execute("INSERT OR IGNORE INTO sources(id,name,url,enabled,created_at,updated_at) VALUES(?1,?2,?3,?4,?5,?5)",params![id,name,url,source.get("enabled").and_then(Value::as_i64).unwrap_or(1),updated_at])?;
                tx.execute("UPDATE sources SET name=?2,enabled=?3,updated_at=?4 WHERE url=?1 AND updated_at<?4",params![url,name,source.get("enabled").and_then(Value::as_i64).unwrap_or(1),updated_at])?;
            }
        }
        let mut article_id_map:HashMap<String,String>=HashMap::new();
        for article in snapshot.get("savedArticles").and_then(Value::as_array).into_iter().flatten() {
            let (Some(remote_id),Some(canonical),Some(title),Some(source_url))=(article.get("id").and_then(Value::as_str),article.get("canonicalUrl").and_then(Value::as_str),article.get("titleOriginal").and_then(Value::as_str),article.get("sourceUrl").and_then(Value::as_str)) else {continue;};
            let source_id=tx.query_row("SELECT id FROM sources WHERE url=?1",[source_url],|row|row.get::<_,String>(0)).optional()?.unwrap_or_else(||article.get("sourceId").and_then(Value::as_str).unwrap_or_default().to_owned());
            if source_id.is_empty(){continue;}
            let fetched_at=article.get("fetchedAt").and_then(Value::as_str).unwrap_or_default();
            tx.execute("INSERT OR IGNORE INTO articles(id,source_id,canonical_url,title_original,title_vi,excerpt_original,excerpt_vi,language,published_at,fetched_at,content_hash,saved,created_at,updated_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,1,?10,?12)",params![remote_id,source_id,canonical,title,article.get("titleVi").and_then(Value::as_str),article.get("excerptOriginal").and_then(Value::as_str),article.get("excerptVi").and_then(Value::as_str),article.get("language").and_then(Value::as_str),article.get("publishedAt").and_then(Value::as_str),fetched_at,article.get("contentHash").and_then(Value::as_str).unwrap_or_default(),article.get("updatedAt").and_then(Value::as_str).unwrap_or(fetched_at)])?;
            let local_id:String=tx.query_row("SELECT id FROM articles WHERE canonical_url=?1",[canonical],|row|row.get(0))?;
            tx.execute("UPDATE articles SET saved=1,title_vi=COALESCE(?2,title_vi),excerpt_vi=COALESCE(?3,excerpt_vi) WHERE id=?1",params![local_id,article.get("titleVi").and_then(Value::as_str),article.get("excerptVi").and_then(Value::as_str)])?;
            if let Some(original_text)=article.get("originalText").and_then(Value::as_str) {
                tx.execute("INSERT INTO article_contents(article_id,original_html,original_text,translated_text,extracted_at,updated_at) VALUES(?1,?2,?3,?4,?5,?5) ON CONFLICT(article_id) DO UPDATE SET original_html=excluded.original_html,original_text=excluded.original_text,translated_text=excluded.translated_text,updated_at=excluded.updated_at",params![local_id,article.get("originalHtml").and_then(Value::as_str),original_text,article.get("translatedText").and_then(Value::as_str),article.get("contentUpdatedAt").and_then(Value::as_str).unwrap_or(fetched_at)])?;
            }
            tx.execute("INSERT INTO article_fts(article_id,title,excerpt,content) SELECT ?1,?2,?3,?4 WHERE NOT EXISTS(SELECT 1 FROM article_fts WHERE article_id=?1)",params![local_id,title,article.get("excerptOriginal").and_then(Value::as_str).unwrap_or_default(),article.get("originalText").and_then(Value::as_str).unwrap_or_default()])?;
            article_id_map.insert(remote_id.to_owned(),local_id);
        }
        for change in sorted {
            let Some(id) = change.get("id").and_then(Value::as_str) else { continue; };
            let exists: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM sync_changes WHERE id=?1)", [id], |row| row.get(0))?;
            if exists { continue; }
            let entity_type = change.get("entityType").and_then(Value::as_str).unwrap_or_default();
            let entity_id = change.get("entityId").and_then(Value::as_str).unwrap_or_default();
            let local_entity_id=article_id_map.get(entity_id).map(String::as_str).unwrap_or(entity_id);
            let operation = change.get("operation").and_then(Value::as_str).unwrap_or_default();
            let payload_text = change.get("payload").and_then(Value::as_str).unwrap_or("{}");
            let payload: Value = serde_json::from_str(payload_text).unwrap_or_else(|_| json!({}));
            match (entity_type,operation) {
                ("source","upsert") => {
                    if let (Some(name),Some(url)) = (payload.get("name").and_then(Value::as_str),payload.get("url").and_then(Value::as_str)) {
                        tx.execute("INSERT INTO sources(id,name,url,created_at,updated_at) VALUES(?1,?2,?3,?4,?4) ON CONFLICT(id) DO UPDATE SET name=?2,url=?3,updated_at=?4",params![entity_id,name,url,now()])?;
                    }
                }
                ("source","delete") => { tx.execute("DELETE FROM sources WHERE id=?1",[entity_id])?; }
                ("topic","upsert") => {
                    if let Some(name)=payload.get("name").and_then(Value::as_str) {
                        tx.execute("INSERT INTO topics(id,name,color,priority,created_at,updated_at) VALUES(?1,?2,?3,?4,?5,?5) ON CONFLICT(id) DO UPDATE SET name=?2,color=?3,priority=?4,updated_at=?5,deleted_at=NULL",params![entity_id,name,payload.get("color").and_then(Value::as_str).unwrap_or("#d1664b"),payload.get("priority").and_then(Value::as_i64).unwrap_or(3),now()])?;
                        tx.execute("DELETE FROM topic_terms WHERE topic_id=?1",[entity_id])?;
                        for (key,kind) in [("includeTerms","include"),("excludeTerms","exclude")] {
                            for term in payload.get(key).and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str) {
                                tx.execute("INSERT OR IGNORE INTO topic_terms(id,topic_id,term,kind) VALUES(?1,?2,?3,?4)",params![Uuid::new_v4().to_string(),entity_id,term,kind])?;
                            }
                        }
                    }
                }
                ("topic","delete") => { tx.execute("UPDATE topics SET deleted_at=?2,updated_at=?2 WHERE id=?1",params![entity_id,now()])?; }
                ("interaction",action) => match action {
                    "save" => { tx.execute("UPDATE articles SET saved=?2,updated_at=?3 WHERE id=?1",params![local_entity_id,payload.get("value").and_then(Value::as_i64).unwrap_or(1),now()])?; }
                    "hide" => { tx.execute("UPDATE articles SET hidden=1,updated_at=?2 WHERE id=?1",params![local_entity_id,now()])?; }
                    "relevant" => { tx.execute("UPDATE articles SET score=score+2,updated_at=?2 WHERE id=?1",params![local_entity_id,now()])?; }
                    "irrelevant" => { tx.execute("UPDATE articles SET score=score-3,updated_at=?2 WHERE id=?1",params![local_entity_id,now()])?; }
                    _ => {}
                },
                ("digest","upsert") => {
                    if let (Some(title),Some(summary))=(payload.get("title").and_then(Value::as_str),payload.get("summary").and_then(Value::as_str)) {
                        let generated_at = payload.get("generatedAt").and_then(Value::as_str).map(ToOwned::to_owned).unwrap_or_else(now);
                        tx.execute("INSERT OR IGNORE INTO digests(id,title,summary,article_ids,generated_at) VALUES(?1,?2,?3,?4,?5)",params![entity_id,title,summary,payload.get("articleIds").cloned().unwrap_or_else(||json!([])).to_string(),generated_at])?;
                    }
                }
                _ => {}
            }
            tx.execute("INSERT INTO sync_changes(id,entity_type,entity_id,operation,payload,hlc,device_id,synced_at,created_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?8)",params![id,entity_type,entity_id,operation,payload_text,change.get("hlc").and_then(Value::as_str).unwrap_or_default(),change.get("deviceId").and_then(Value::as_str).unwrap_or_default(),now()])?;
            applied += 1;
        }
        tx.commit()?;
        Ok(applied)
    }

    fn stats(&self) -> AppResult<Stats> {
        let conn = self.conn()?;
        let unread = conn.query_row("SELECT COUNT(*) FROM articles WHERE read_at IS NULL AND hidden=0", [], |row| row.get(0))?;
        let saved = conn.query_row("SELECT COUNT(*) FROM articles WHERE saved=1", [], |row| row.get(0))?;
        let sources_with_errors = conn.query_row("SELECT COUNT(*) FROM sources WHERE last_error IS NOT NULL", [], |row| row.get(0))?;
        let month = format!("{:04}-{:02}", Utc::now().year(), Utc::now().month());
        let tokens_this_month = conn.query_row("SELECT COALESCE(SUM(input_tokens+output_tokens),0) FROM ai_usage WHERE substr(created_at,1,7)=?1", [month], |row| row.get(0))?;
        Ok(Stats { unread,saved,sources_with_errors,tokens_this_month })
    }

    fn match_article_keywords(&self, article_id: &str) -> AppResult<()> {
        let conn = self.conn()?;
        let text: String = conn.query_row(
            "SELECT lower(title_original || ' ' || COALESCE(excerpt_original,'') || ' ' || COALESCE(title_vi,'') || ' ' || COALESCE(excerpt_vi,'')) FROM articles WHERE id=?1",
            [article_id], |row| row.get(0),
        )?;
        let mut topic_statement = conn.prepare("SELECT id,priority FROM topics WHERE deleted_at IS NULL")?;
        let topics = collect_rows(topic_statement.query_map([], |row| Ok((row.get::<_,String>(0)?,row.get::<_,i64>(1)?)))?)?;
        for (topic_id, priority) in topics {
            let mut term_statement = conn.prepare("SELECT lower(term),kind FROM topic_terms WHERE topic_id=?1")?;
            let terms = collect_rows(term_statement.query_map([&topic_id], |row| Ok((row.get::<_,String>(0)?,row.get::<_,String>(1)?)))?)?;
            let excluded = terms.iter().any(|(term,kind)| kind=="exclude" && text.contains(term));
            let hits = terms.iter().filter(|(term,kind)| kind=="include" && text.contains(term)).count() as f64;
            if hits > 0.0 && !excluded {
                let score = hits * priority as f64;
                conn.execute("INSERT INTO topic_matches(article_id,topic_id,keyword_score,final_score,matched_at) VALUES(?1,?2,?3,?3,?4) ON CONFLICT(article_id,topic_id) DO UPDATE SET keyword_score=?3,final_score=?3,matched_at=?4", params![article_id,topic_id,score,now()])?;
                conn.execute("UPDATE articles SET score=(SELECT COALESCE(SUM(final_score),0) FROM topic_matches WHERE article_id=?1) WHERE id=?1", [article_id])?;
            } else {
                conn.execute("DELETE FROM topic_matches WHERE article_id=?1 AND topic_id=?2", params![article_id,topic_id])?;
            }
        }
        Ok(())
    }

    fn rematch_all_articles(&self) -> AppResult<()> {
        let ids: Vec<String> = {
            let conn = self.conn()?;
            let mut statement = conn.prepare("SELECT id FROM articles")?;
            let rows = statement.query_map([], |row| row.get::<_,String>(0))?;
            collect_rows(rows)?
        };
        for id in ids { self.match_article_keywords(&id)?; }
        Ok(())
    }

    fn record_sync_change(&self, entity_type: &str, entity_id: &str, operation: &str, payload: Value) -> AppResult<()> {
        self.conn()?.execute(
            "INSERT INTO sync_changes(id,entity_type,entity_id,operation,payload,hlc,device_id,created_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
            params![Uuid::new_v4().to_string(),entity_type,entity_id,operation,payload.to_string(),self.hlc(),self.device_id,now()],
        )?;
        Ok(())
    }

    fn hlc(&self) -> String {
        format!("{}-000000-{}", Utc::now().timestamp_millis(), self.device_id)
    }
}

fn article_from_row(row: &Row<'_>) -> rusqlite::Result<Article> {
    let topics: String = row.get(17)?;
    Ok(Article {
        id:row.get(0)?,source_id:row.get(1)?,source_name:row.get(2)?,canonical_url:row.get(3)?,title_original:row.get(4)?,title_vi:row.get(5)?,
        excerpt_original:row.get(6)?,excerpt_vi:row.get(7)?,language:row.get(8)?,published_at:row.get(9)?,fetched_at:row.get(10)?,score:row.get(11)?,
        saved:row.get::<_,i64>(12)?!=0,hidden:row.get::<_,i64>(13)?!=0,has_content:row.get::<_,i64>(14)?!=0,content_original:row.get(15)?,content_vi:row.get(16)?,
        topic_names:topics.split(',').map(str::trim).filter(|v|!v.is_empty()).map(ToOwned::to_owned).collect(),
    })
}

fn set_setting_tx(tx: &Transaction<'_>, key: &str, value: &str, syncable: bool) -> rusqlite::Result<()> {
    tx.execute(
        "INSERT INTO settings(key,value,syncable,updated_at) VALUES(?1,?2,?3,?4) ON CONFLICT(key) DO UPDATE SET value=excluded.value,syncable=excluded.syncable,updated_at=excluded.updated_at",
        params![key,value,syncable,now()],
    )?;
    Ok(())
}

fn collect_rows<T>(rows: rusqlite::MappedRows<'_, impl FnMut(&Row<'_>) -> rusqlite::Result<T>>) -> AppResult<Vec<T>> {
    Ok(rows.collect::<Result<Vec<_>,_>>()?)
}

fn query_json_rows(conn: &Connection, sql: &str, mapper: impl Fn(&Row<'_>) -> Value) -> AppResult<Vec<Value>> {
    let mut statement = conn.prepare(sql)?;
    let rows = statement.query_map([], |row| Ok(mapper(row)))?;
    collect_rows(rows)
}

pub fn now() -> String {
    Utc::now().to_rfc3339()
}

fn normalize(values: &[f32]) -> Vec<f32> {
    let norm = values.iter().map(|value| value * value).sum::<f32>().sqrt();
    if norm <= f32::EPSILON { return values.to_vec(); }
    values.iter().map(|value| value / norm).collect()
}

fn vector_table(model: &str, dimensions: usize) -> String {
    use sha2::{Digest, Sha256};
    let digest = hex::encode(Sha256::digest(model.as_bytes()));
    format!("vec_articles_{}_{}", &digest[..12], dimensions)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn database() -> Database {
        Database::open(Path::new(":memory:")).expect("in-memory database")
    }

    #[test]
    fn saves_topics_and_respects_exclusions() {
        let db = database();
        let source = db.add_source("Test", "https://example.com/feed.xml").unwrap();
        db.save_topic(&SaveTopicInput { id:None,name:"AI".into(),color:"#fff".into(),priority:5,include_terms:vec!["artificial intelligence".into()],exclude_terms:vec!["game".into()] }).unwrap();
        let accepted = db.insert_article(&NewArticle { source_id:source.clone(),canonical_url:"https://example.com/1".into(),title:"Artificial intelligence research".into(),excerpt:None,language:Some("en".into()),published_at:None,content_hash:"1".into() }).unwrap().unwrap();
        db.insert_article(&NewArticle { source_id:source,canonical_url:"https://example.com/2".into(),title:"Artificial intelligence game".into(),excerpt:None,language:Some("en".into()),published_at:None,content_hash:"2".into() }).unwrap();
        assert_eq!(db.article_by_id(&accepted).unwrap().unwrap().topic_names, vec!["AI"]);
        assert_eq!(db.list_articles(None, 10).unwrap().iter().filter(|a| !a.topic_names.is_empty()).count(), 1);
    }

    #[test]
    fn persistent_jobs_are_claimed_once() {
        let db = database();
        db.enqueue("test", json!({"ok":true}), None).unwrap();
        let job = db.claim_next_job().unwrap().unwrap();
        assert_eq!(job.kind, "test");
        assert!(db.claim_next_job().unwrap().is_none());
        db.complete_job(&job.id).unwrap();
    }

    #[test]
    fn clusters_nearby_article_vectors() {
        let db=database();
        let source=db.add_source("Test","https://example.com/feed.xml").unwrap();
        let first=db.insert_article(&NewArticle{source_id:source.clone(),canonical_url:"https://example.com/a".into(),title:"Shared event one".into(),excerpt:None,language:Some("en".into()),published_at:None,content_hash:"a".into()}).unwrap().unwrap();
        let second=db.insert_article(&NewArticle{source_id:source,canonical_url:"https://example.com/b".into(),title:"Shared event two".into(),excerpt:None,language:Some("en".into()),published_at:None,content_hash:"b".into()}).unwrap().unwrap();
        db.save_embedding(&first,"test-model",&[1.0,0.0,0.0]).unwrap();
        db.save_embedding(&second,"test-model",&[0.999,0.01,0.0]).unwrap();
        let clusters=db.list_clusters().unwrap();
        assert_eq!(clusters.len(),1);
        assert_eq!(clusters[0].article_ids.len(),2);
    }
}
