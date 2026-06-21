use crate::db::Database;
use crate::error::{AppError, AppResult};
use crate::models::AiSettingsInput;
use async_trait::async_trait;
use reqwest::Client;
use serde_json::{json, Value};
use std::sync::Arc;

const KEYRING_SERVICE: &str = "com.dainguyen.briefly";

#[derive(Debug, Clone)]
pub struct AiText {
    pub text: String,
    pub input_tokens: i64,
    pub output_tokens: i64,
}

#[async_trait]
pub trait AiProvider: Send + Sync {
    fn name(&self) -> &'static str;
    fn model(&self) -> &str;
    async fn translate(&self, text: &str, source_language: Option<&str>) -> AppResult<AiText>;
    async fn embed(&self, text: &str) -> AppResult<Vec<f32>>;
    async fn summarize(&self, text: &str) -> AppResult<AiText>;
    async fn classify(&self, text: &str, labels: &[String]) -> AppResult<AiText>;
    async fn test_connection(&self) -> AppResult<String>;
}

#[derive(Clone)]
pub struct AiRouter {
    db: Arc<Database>,
    client: Client,
}

impl AiRouter {
    pub fn new(db: Arc<Database>) -> AppResult<Self> {
        Ok(Self {
            db,
            client: Client::builder().connect_timeout(std::time::Duration::from_secs(10)).timeout(std::time::Duration::from_secs(120)).build()?,
        })
    }

    pub fn save_configuration(&self, input: &AiSettingsInput) -> AppResult<()> {
        if !matches!(input.provider.as_str(), "openai" | "gemini" | "ollama") {
            return Err(AppError::InvalidInput("provider must be openai, gemini or ollama".into()));
        }
        if !matches!(input.purpose.as_str(), "translation" | "embedding" | "summary") {
            return Err(AppError::InvalidInput("unknown AI purpose".into()));
        }
        if input.model.trim().is_empty() { return Err(AppError::InvalidInput("model is required".into())); }
        self.db.set_setting(&format!("{}_provider",input.purpose), &input.provider, true)?;
        self.db.set_setting(&format!("{}_model",input.purpose), input.model.trim(), true)?;
        if input.provider == "ollama" {
            if let Some(base_url) = input.base_url.as_deref() {
                if !base_url.starts_with("http://127.0.0.1:") && !base_url.starts_with("http://localhost:") {
                    return Err(AppError::InvalidInput("Ollama URL must point to localhost".into()));
                }
                self.db.set_setting("ollama_base_url", base_url.trim_end_matches('/'), false)?;
            }
        } else if let Some(key) = input.api_key.as_deref().filter(|value| !value.trim().is_empty()) {
            set_secret(&format!("{}_api_key",input.provider), key)?;
        }
        if input.purpose == "embedding" {
            for topic_id in self.db.topic_ids()? {
                self.db.enqueue("embed_topic", json!({"topicId":topic_id}), None)?;
            }
        }
        Ok(())
    }

    pub fn provider(&self, purpose: &str) -> AppResult<Box<dyn AiProvider>> {
        let settings = self.db.settings()?;
        let (provider, model) = match purpose {
            "translation" => (settings.translation_provider, settings.translation_model),
            "embedding" => (settings.embedding_provider, settings.embedding_model),
            "summary" => (settings.summary_provider, settings.summary_model),
            _ => return Err(AppError::InvalidInput(format!("unknown AI purpose: {purpose}"))),
        };
        match provider.as_str() {
            "openai" => Ok(Box::new(OpenAiProvider { client:self.client.clone(),api_key:get_secret("openai_api_key")?,model })),
            "gemini" => Ok(Box::new(GeminiProvider { client:self.client.clone(),api_key:get_secret("gemini_api_key")?,model })),
            "ollama" => Ok(Box::new(OllamaProvider { client:self.client.clone(),base_url:settings.ollama_base_url.trim_end_matches('/').to_owned(),model })),
            _ => Err(AppError::Ai(format!("unsupported provider: {provider}"))),
        }
    }

    pub async fn translate(&self, text: &str, language: Option<&str>) -> AppResult<(String,String,String)> {
        self.db.ensure_ai_budget()?;
        let provider = self.provider("translation")?;
        let result = provider.translate(text,language).await?;
        self.db.record_ai_usage(provider.name(),provider.model(),"translation",result.input_tokens,result.output_tokens)?;
        Ok((result.text,provider.name().into(),provider.model().into()))
    }

    pub async fn embed(&self, text: &str) -> AppResult<(Vec<f32>,String)> {
        self.db.ensure_ai_budget()?;
        let provider = self.provider("embedding")?;
        let result = provider.embed(text).await?;
        self.db.record_ai_usage(provider.name(),provider.model(),"embedding",estimate_tokens(text),0)?;
        Ok((result,provider.model().into()))
    }

    pub async fn summarize(&self, text: &str) -> AppResult<(String,String,String)> {
        self.db.ensure_ai_budget()?;
        let provider = self.provider("summary")?;
        let result = provider.summarize(text).await?;
        self.db.record_ai_usage(provider.name(),provider.model(),"summary",result.input_tokens,result.output_tokens)?;
        Ok((result.text,provider.name().into(),provider.model().into()))
    }

    pub async fn test(&self, purpose: &str) -> AppResult<String> {
        self.provider(purpose)?.test_connection().await
    }
}

struct OpenAiProvider { client:Client, api_key:String, model:String }

impl OpenAiProvider {
    async fn chat(&self, system: &str, user: &str) -> AppResult<AiText> {
        let response = self.client.post("https://api.openai.com/v1/chat/completions")
            .bearer_auth(&self.api_key)
            .json(&json!({"model":self.model,"temperature":0.1,"messages":[{"role":"system","content":system},{"role":"user","content":user}]}))
            .send().await?;
        let status = response.status();
        let value: Value = response.json().await?;
        if !status.is_success() { return Err(AppError::Ai(api_error(&value,status.as_u16()))); }
        let text = value.pointer("/choices/0/message/content").and_then(Value::as_str).ok_or_else(|| AppError::Ai("OpenAI returned no text".into()))?.trim().to_owned();
        Ok(AiText { text,input_tokens:value.pointer("/usage/prompt_tokens").and_then(Value::as_i64).unwrap_or_else(|| estimate_tokens(user)),output_tokens:value.pointer("/usage/completion_tokens").and_then(Value::as_i64).unwrap_or(0) })
    }
}

#[async_trait]
impl AiProvider for OpenAiProvider {
    fn name(&self)->&'static str{"openai"} fn model(&self)->&str{&self.model}
    async fn translate(&self,text:&str,source_language:Option<&str>)->AppResult<AiText>{ self.chat(translation_system(),&format!("Ngôn ngữ nguồn: {}\n\n{}",source_language.unwrap_or("tự động phát hiện"),text)).await }
    async fn embed(&self,text:&str)->AppResult<Vec<f32>>{ let response=self.client.post("https://api.openai.com/v1/embeddings").bearer_auth(&self.api_key).json(&json!({"model":self.model,"input":text})).send().await?; let status=response.status(); let value:Value=response.json().await?; if !status.is_success(){return Err(AppError::Ai(api_error(&value,status.as_u16())));} value.pointer("/data/0/embedding").and_then(Value::as_array).ok_or_else(||AppError::Ai("OpenAI returned no embedding".into()))?.iter().map(|v|v.as_f64().map(|n|n as f32).ok_or_else(||AppError::Ai("invalid embedding value".into()))).collect() }
    async fn summarize(&self,text:&str)->AppResult<AiText>{self.chat(summary_system(),text).await}
    async fn classify(&self,text:&str,labels:&[String])->AppResult<AiText>{self.chat("Chọn các nhãn liên quan. Chỉ trả về JSON array, không giải thích.",&format!("Nhãn: {}\n\nNội dung: {text}",labels.join(", "))).await}
    async fn test_connection(&self)->AppResult<String>{let result=self.chat("Trả lời đúng một từ: OK","Kiểm tra kết nối").await?;Ok(format!("OpenAI / {}: {}",self.model,result.text))}
}

struct GeminiProvider { client:Client, api_key:String, model:String }

impl GeminiProvider {
    async fn generate(&self, system:&str, user:&str)->AppResult<AiText>{
        let url=format!("https://generativelanguage.googleapis.com/v1beta/models/{}:generateContent?key={}",self.model,self.api_key);
        let response=self.client.post(url).json(&json!({"systemInstruction":{"parts":[{"text":system}]},"contents":[{"role":"user","parts":[{"text":user}]}],"generationConfig":{"temperature":0.1}})).send().await?;
        let status=response.status(); let value:Value=response.json().await?;
        if !status.is_success(){return Err(AppError::Ai(api_error(&value,status.as_u16())));}
        let text=value.pointer("/candidates/0/content/parts/0/text").and_then(Value::as_str).ok_or_else(||AppError::Ai("Gemini returned no text".into()))?.trim().to_owned();
        Ok(AiText{text,input_tokens:value.pointer("/usageMetadata/promptTokenCount").and_then(Value::as_i64).unwrap_or_else(||estimate_tokens(user)),output_tokens:value.pointer("/usageMetadata/candidatesTokenCount").and_then(Value::as_i64).unwrap_or(0)})
    }
}

#[async_trait]
impl AiProvider for GeminiProvider {
    fn name(&self)->&'static str{"gemini"} fn model(&self)->&str{&self.model}
    async fn translate(&self,text:&str,source_language:Option<&str>)->AppResult<AiText>{self.generate(translation_system(),&format!("Ngôn ngữ nguồn: {}\n\n{}",source_language.unwrap_or("tự động phát hiện"),text)).await}
    async fn embed(&self,text:&str)->AppResult<Vec<f32>>{let url=format!("https://generativelanguage.googleapis.com/v1beta/models/{}:embedContent?key={}",self.model,self.api_key);let response=self.client.post(url).json(&json!({"content":{"parts":[{"text":text}]}})).send().await?;let status=response.status();let value:Value=response.json().await?;if !status.is_success(){return Err(AppError::Ai(api_error(&value,status.as_u16())));}value.pointer("/embedding/values").and_then(Value::as_array).ok_or_else(||AppError::Ai("Gemini returned no embedding".into()))?.iter().map(|v|v.as_f64().map(|n|n as f32).ok_or_else(||AppError::Ai("invalid embedding value".into()))).collect()}
    async fn summarize(&self,text:&str)->AppResult<AiText>{self.generate(summary_system(),text).await}
    async fn classify(&self,text:&str,labels:&[String])->AppResult<AiText>{self.generate("Chọn các nhãn liên quan. Chỉ trả về JSON array, không giải thích.",&format!("Nhãn: {}\n\nNội dung: {text}",labels.join(", "))).await}
    async fn test_connection(&self)->AppResult<String>{let result=self.generate("Trả lời đúng một từ: OK","Kiểm tra kết nối").await?;Ok(format!("Gemini / {}: {}",self.model,result.text))}
}

struct OllamaProvider { client:Client, base_url:String, model:String }

impl OllamaProvider {
    async fn chat(&self,system:&str,user:&str)->AppResult<AiText>{let response=self.client.post(format!("{}/api/chat",self.base_url)).json(&json!({"model":self.model,"stream":false,"messages":[{"role":"system","content":system},{"role":"user","content":user}],"options":{"temperature":0.1}})).send().await?;let status=response.status();let value:Value=response.json().await?;if !status.is_success(){return Err(AppError::Ai(api_error(&value,status.as_u16())));}let text=value.pointer("/message/content").and_then(Value::as_str).ok_or_else(||AppError::Ai("Ollama returned no text".into()))?.trim().to_owned();Ok(AiText{text,input_tokens:value.get("prompt_eval_count").and_then(Value::as_i64).unwrap_or_else(||estimate_tokens(user)),output_tokens:value.get("eval_count").and_then(Value::as_i64).unwrap_or(0)})}
}

#[async_trait]
impl AiProvider for OllamaProvider {
    fn name(&self)->&'static str{"ollama"} fn model(&self)->&str{&self.model}
    async fn translate(&self,text:&str,source_language:Option<&str>)->AppResult<AiText>{self.chat(translation_system(),&format!("Ngôn ngữ nguồn: {}\n\n{}",source_language.unwrap_or("tự động phát hiện"),text)).await}
    async fn embed(&self,text:&str)->AppResult<Vec<f32>>{let response=self.client.post(format!("{}/api/embed",self.base_url)).json(&json!({"model":self.model,"input":text})).send().await?;let status=response.status();let value:Value=response.json().await?;if !status.is_success(){return Err(AppError::Ai(api_error(&value,status.as_u16())));}value.pointer("/embeddings/0").and_then(Value::as_array).ok_or_else(||AppError::Ai("Ollama returned no embedding".into()))?.iter().map(|v|v.as_f64().map(|n|n as f32).ok_or_else(||AppError::Ai("invalid embedding value".into()))).collect()}
    async fn summarize(&self,text:&str)->AppResult<AiText>{self.chat(summary_system(),text).await}
    async fn classify(&self,text:&str,labels:&[String])->AppResult<AiText>{self.chat("Chọn các nhãn liên quan. Chỉ trả về JSON array, không giải thích.",&format!("Nhãn: {}\n\nNội dung: {text}",labels.join(", "))).await}
    async fn test_connection(&self)->AppResult<String>{let result=self.chat("Trả lời đúng một từ: OK","Kiểm tra kết nối").await?;Ok(format!("Ollama / {}: {}",self.model,result.text))}
}

fn translation_system()->&'static str{"Bạn là biên dịch viên tin tức. Dịch trung thực sang tiếng Việt. Không thêm, không lược bỏ, không suy diễn. Giữ nguyên tên người, tổ chức, số liệu, đơn vị, URL và cấu trúc đoạn. Chỉ trả về bản dịch."}
fn summary_system()->&'static str{"Bạn là biên tập viên bản tin cá nhân. Viết bản tổng hợp tiếng Việt ngắn, trung thực, nhóm các bài cùng sự kiện và nêu khác biệt giữa nguồn. Mỗi ý phải ghi nguồn trong ngoặc vuông. Không tạo dữ kiện không có trong đầu vào."}
fn estimate_tokens(text:&str)->i64{((text.chars().count() as f64)/3.5).ceil() as i64}
fn api_error(value:&Value,status:u16)->String{value.pointer("/error/message").or_else(||value.get("error")).and_then(Value::as_str).map(ToOwned::to_owned).unwrap_or_else(||format!("provider returned HTTP {status}"))}

fn set_secret(account:&str,value:&str)->AppResult<()> { keyring::Entry::new(KEYRING_SERVICE,account).map_err(|error|AppError::Keyring(error.to_string()))?.set_password(value).map_err(|error|AppError::Keyring(error.to_string())) }
fn get_secret(account:&str)->AppResult<String> { keyring::Entry::new(KEYRING_SERVICE,account).map_err(|error|AppError::Keyring(error.to_string()))?.get_password().map_err(|_|AppError::Keyring(format!("missing secret: {account}"))) }
