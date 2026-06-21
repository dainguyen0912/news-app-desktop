use crate::ai::AiRouter;
use crate::db::Database;
use crate::error::{AppError, AppResult};
use crate::ingestion::IngestionService;
use crate::models::Article;
use crate::security::content_hash;
use crate::sync::SyncService;
use chrono::Utc;
use serde_json::json;
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobOutcome { Completed, DigestCreated }

#[derive(Clone)]
pub struct Worker {
    db: Arc<Database>,
    ingestion: IngestionService,
    ai: AiRouter,
    sync: SyncService,
}

impl Worker {
    pub fn new(db:Arc<Database>,ingestion:IngestionService,ai:AiRouter,sync:SyncService)->Self{Self{db,ingestion,ai,sync}}

    pub async fn run_available(&self,limit:usize)->AppResult<Vec<JobOutcome>>{
        let mut outcomes=Vec::new();
        for _ in 0..limit {
            let Some(job)=self.db.claim_next_job()? else {break;};
            match self.process(&job.kind,&job.payload).await {
                Ok(outcome)=>{self.db.complete_job(&job.id)?;outcomes.push(outcome);}
                Err(error)=>{self.db.fail_job(&job,&error.to_string())?;}
            }
        }
        Ok(outcomes)
    }

    async fn process(&self,kind:&str,payload:&serde_json::Value)->AppResult<JobOutcome>{
        match kind {
            "refresh_source"=>{let id=payload.get("sourceId").and_then(|v|v.as_str()).ok_or_else(||AppError::InvalidInput("refresh job has no sourceId".into()))?;self.ingestion.refresh_source(id).await?;}
            "translate_metadata"=>{let id=article_id(payload)?;self.translate_metadata(id).await?;}
            "translate_content"=>{let id=article_id(payload)?;self.translate_existing_content(id).await?;}
            "embed_article"=>{let id=article_id(payload)?;self.embed_article(id).await?;}
            "embed_topic"=>{let id=payload.get("topicId").and_then(|v|v.as_str()).ok_or_else(||AppError::InvalidInput("embedding job has no topicId".into()))?;self.embed_topic(id).await?;}
            "generate_digest"=>{self.generate_digest().await?;return Ok(JobOutcome::DigestCreated);}
            "sync"=>{self.sync.sync_now().await?;}
            _=>return Err(AppError::InvalidInput(format!("unknown job type: {kind}"))),
        }
        Ok(JobOutcome::Completed)
    }

    async fn translate_metadata(&self,article_id:&str)->AppResult<()> {
        let Some((title,excerpt,language,_,_))=self.db.article_texts(article_id)? else{return Ok(());};
        let title_hash=content_hash(&[&title]);
        if language.as_deref()==Some("vie") || language.as_deref()==Some("vi") {
            self.db.save_translation(article_id,"title",&title_hash,language.as_deref(),"identity","identity",&title)?;
            if let Some(excerpt)=excerpt {self.db.save_translation(article_id,"excerpt",&content_hash(&[&excerpt]),language.as_deref(),"identity","identity",&excerpt)?;}
        } else {
            let (translated,provider,model)=self.ai.translate(&title,language.as_deref()).await?;
            self.db.save_translation(article_id,"title",&title_hash,language.as_deref(),&provider,&model,&translated)?;
            if let Some(excerpt)=excerpt.filter(|value|!value.trim().is_empty()) {
                let (translated,provider,model)=self.ai.translate(&excerpt,language.as_deref()).await?;
                self.db.save_translation(article_id,"excerpt",&content_hash(&[&excerpt]),language.as_deref(),&provider,&model,&translated)?;
            }
        }
        Ok(())
    }

    async fn embed_article(&self,article_id:&str)->AppResult<()> {
        let Some(article)=self.db.article_by_id(article_id)? else{return Ok(());};
        let text=format!("{}\n{}",article.title_vi.as_deref().unwrap_or(&article.title_original),article.excerpt_vi.as_deref().or(article.excerpt_original.as_deref()).unwrap_or_default());
        let (embedding,model)=self.ai.embed(&text).await?;
        self.db.save_embedding(article_id,&model,&embedding)
    }

    async fn embed_topic(&self,topic_id:&str)->AppResult<()> {
        let Some(text)=self.db.topic_embedding_text(topic_id)? else{return Ok(());};
        let (embedding,model)=self.ai.embed(&text).await?;
        self.db.save_topic_embedding(topic_id,&model,&embedding)
    }

    async fn translate_existing_content(&self,article_id:&str)->AppResult<()> {
        let Some((_,_,language,content,translated))=self.db.article_texts(article_id)? else{return Ok(());};
        if translated.is_some(){return Ok(());}
        let Some(content)=content else{return Err(AppError::Other("article content has not been extracted".into()));};
        let (translated,provider,model)=self.translate_chunks(&content,language.as_deref()).await?;
        self.db.save_translation(article_id,"content",&content_hash(&[&content]),language.as_deref(),&provider,&model,&translated)
    }

    async fn translate_chunks(&self,text:&str,language:Option<&str>)->AppResult<(String,String,String)> {
        if language==Some("vie")||language==Some("vi"){return Ok((text.to_owned(),"identity".into(),"identity".into()));}
        let chunks=chunk_text(text,6000);
        let mut translated=Vec::with_capacity(chunks.len());
        let mut provider=String::new();let mut model=String::new();
        for chunk in chunks {let (value,p,m)=self.ai.translate(&chunk,language).await?;translated.push(value);provider=p;model=m;}
        Ok((translated.join("\n\n"),provider,model))
    }

    pub async fn open_article(&self,article_id:&str)->AppResult<Article>{
        self.db.record_interaction(article_id,"open")?;
        self.hydrate_article(article_id).await
    }

    async fn hydrate_article(&self,article_id:&str)->AppResult<Article>{
        let article=self.db.article_by_id(article_id)?.ok_or_else(||AppError::InvalidInput("article not found".into()))?;
        if !article.has_content {
            let (html,text)=self.ingestion.extract_article(&article.canonical_url).await?;
            self.db.save_content(article_id,&html,&text)?;
        }
        if let Err(error)=self.translate_existing_content(article_id).await {
            self.db.enqueue("translate_content",json!({"articleId":article_id}),None)?;
            tracing::warn!(article_id,error=%error,"content translation deferred");
        }
        self.db.article_by_id(article_id)?.ok_or_else(||AppError::InvalidInput("article disappeared after extraction".into()))
    }

    pub async fn generate_digest(&self)->AppResult<String>{
        let candidates=self.db.digest_candidates(20)?;
        if candidates.is_empty(){return Err(AppError::InvalidInput("không có bài viết để tạo bản tin".into()));}
        let mut sections=Vec::new();let mut ids=Vec::new();
        for article in candidates {
            let article=if !article.has_content {self.hydrate_article(&article.id).await.unwrap_or(article)}else{article};
            let body=article.content_vi.as_deref().or(article.excerpt_vi.as_deref()).or(article.content_original.as_deref()).or(article.excerpt_original.as_deref()).unwrap_or_default();
            let section=format!("[{}] {}\n{}",article.source_name,article.title_vi.as_deref().unwrap_or(&article.title_original),body);
            if sections.iter().map(String::len).sum::<usize>()+section.len()>90_000{break;}
            sections.push(section);ids.push(article.id);
        }
        let input=sections.join("\n\n---\n\n");
        let (summary,provider,model)=self.ai.summarize(&input).await?;
        let title=format!("Bản tin ngày {}",Utc::now().format("%d/%m/%Y"));
        self.db.create_digest(&title,&summary,&ids,Some(&provider),Some(&model))
    }
}

fn article_id(payload:&serde_json::Value)->AppResult<&str>{payload.get("articleId").and_then(|v|v.as_str()).ok_or_else(||AppError::InvalidInput("job has no articleId".into()))}

fn chunk_text(text:&str,max_chars:usize)->Vec<String>{
    let mut chunks=Vec::new();let mut current=String::new();
    for paragraph in text.split("\n\n") {
        if paragraph.chars().count()>max_chars {
            if !current.is_empty(){chunks.push(std::mem::take(&mut current));}
            let mut part=String::new();for ch in paragraph.chars(){part.push(ch);if part.chars().count()>=max_chars{chunks.push(std::mem::take(&mut part));}}if !part.is_empty(){chunks.push(part);}continue;
        }
        if current.chars().count()+paragraph.chars().count()+2>max_chars && !current.is_empty(){chunks.push(std::mem::take(&mut current));}
        if !current.is_empty(){current.push_str("\n\n");}current.push_str(paragraph);
    }
    if !current.is_empty(){chunks.push(current);}chunks
}

#[cfg(test)]
mod tests {use super::*;#[test]fn chunks_on_paragraph_boundaries(){let text=format!("{}\n\n{}","a".repeat(50),"b".repeat(50));let chunks=chunk_text(&text,60);assert_eq!(chunks.len(),2);assert!(chunks[0].starts_with('a'));assert!(chunks[1].starts_with('b'));}}
