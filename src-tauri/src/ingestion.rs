use crate::db::Database;
use crate::error::{AppError, AppResult};
use crate::models::NewArticle;
use crate::security::{canonicalize_url, content_hash, SafeHttp};
use feed_rs::parser;
use reqwest::StatusCode;
use scraper::{Html, Selector};
use std::sync::Arc;

#[derive(Clone)]
pub struct IngestionService {
    db: Arc<Database>,
    http: SafeHttp,
}

impl IngestionService {
    pub fn new(db: Arc<Database>, http: SafeHttp) -> Self { Self { db, http } }

    pub async fn refresh_source(&self, source_id: &str) -> AppResult<usize> {
        let Some((_name,url,etag,last_modified)) = self.db.source_by_id(source_id)? else {
            return Err(AppError::InvalidInput("source does not exist or is disabled".into()));
        };
        let fetched = match self.http.get(&url, etag.as_deref(), last_modified.as_deref()).await {
            Ok(value) => value,
            Err(error) => {
                self.db.update_source_fetch(source_id, None, None, Some(&error.to_string()))?;
                return Err(error);
            }
        };
        if fetched.status == StatusCode::NOT_MODIFIED {
            self.db.update_source_fetch(source_id, fetched.etag.as_deref(), fetched.last_modified.as_deref(), None)?;
            return Ok(0);
        }
        let feed = parser::parse(&fetched.body[..]).map_err(|error| AppError::Other(format!("invalid RSS/Atom feed: {error}")))?;
        let mut inserted = 0;
        for entry in feed.entries {
            let Some(link) = entry.links.iter().find(|link| link.rel.as_deref().unwrap_or("alternate") == "alternate").or_else(|| entry.links.first()) else { continue; };
            let canonical_url = match canonicalize_url(&link.href) { Ok(value) => value, Err(_) => continue };
            let title = entry.title.as_ref().map(|title| title.content.trim().to_owned()).filter(|value| !value.is_empty()).unwrap_or_else(|| "Untitled".into());
            let raw_excerpt = entry.summary.as_ref().map(|summary| summary.content.clone()).or_else(|| entry.content.as_ref().and_then(|content| content.body.clone()));
            let excerpt = raw_excerpt.as_deref().map(clean_text).filter(|value| !value.is_empty());
            let language_source = format!("{} {}", title, excerpt.as_deref().unwrap_or_default());
            let language = whatlang::detect(&language_source).map(|info| info.lang().code().to_owned());
            let published_at = entry.published.or(entry.updated).map(|value| value.to_rfc3339());
            let hash = content_hash(&[&canonical_url,&title,excerpt.as_deref().unwrap_or_default()]);
            if self.db.insert_article(&NewArticle { source_id:source_id.to_owned(),canonical_url,title,excerpt,language,published_at,content_hash:hash })?.is_some() {
                inserted += 1;
            }
        }
        self.db.update_source_fetch(source_id, fetched.etag.as_deref(), fetched.last_modified.as_deref(), None)?;
        Ok(inserted)
    }

    pub async fn extract_article(&self, article_url: &str) -> AppResult<(String,String)> {
        let fetched = self.http.get(article_url, None, None).await?;
        if let Some(content_type) = &fetched.content_type {
            if !content_type.contains("html") && !content_type.contains("text/plain") {
                return Err(AppError::InvalidInput(format!("unsupported article content type: {content_type}")));
            }
        }
        let html = String::from_utf8_lossy(&fetched.body).into_owned();
        let cleaned_html = ammonia::Builder::default()
            .tags(["article","main","section","div","p","h1","h2","h3","h4","blockquote","ul","ol","li","strong","em","a","br"].into_iter().collect())
            .clean(&html).to_string();
        let text = extract_main_text(&html);
        if text.chars().count() < 120 {
            return Err(AppError::Other("could not identify enough article text".into()));
        }
        Ok((cleaned_html,text))
    }
}

pub fn clean_text(html: &str) -> String {
    let fragment = Html::parse_fragment(html);
    fragment.root_element().text().map(str::trim).filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" ")
}

fn extract_main_text(html: &str) -> String {
    let document = Html::parse_document(html);
    let containers = ["article", "main", "[role='main']", ".article-body", ".post-content", ".entry-content"];
    let paragraph_selector = Selector::parse("p, h2, h3, blockquote, li").expect("static selector");
    for candidate in containers {
        let selector = Selector::parse(candidate).expect("static selector");
        if let Some(container) = document.select(&selector).max_by_key(|node| node.text().map(str::len).sum::<usize>()) {
            let text = container.select(&paragraph_selector).map(|element| element.text().map(str::trim).filter(|value| !value.is_empty()).collect::<Vec<_>>().join(" ")).filter(|value| value.len() >= 30).collect::<Vec<_>>().join("\n\n");
            if text.chars().count() >= 120 { return text; }
        }
    }
    document.select(&paragraph_selector).map(|element| element.text().map(str::trim).filter(|value| !value.is_empty()).collect::<Vec<_>>().join(" ")).filter(|value| value.len() >= 40).collect::<Vec<_>>().join("\n\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_article_paragraphs_without_navigation() {
        let html = r#"<nav>Menu menu menu</nav><article><h1>Title</h1><p>This is a sufficiently long first paragraph that contains the core story and useful context for readers.</p><p>This is another sufficiently long paragraph with more facts and details for the extraction test.</p></article><footer>Footer</footer>"#;
        let text = extract_main_text(html);
        assert!(text.contains("core story"));
        assert!(!text.contains("Menu menu"));
    }
}

