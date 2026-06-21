use crate::ai::AiRouter;
use crate::db::Database;
use crate::error::AppError;
use crate::jobs::Worker;
use crate::models::{AddSourceInput,AiSettingsInput,AppSettings,Article,Dashboard,SaveTopicInput,SyncSetupInput};
use crate::sync::SyncService;
use std::sync::Arc;
use tauri::State;
use tauri_plugin_autostart::ManagerExt;

pub struct AppState {
    pub db:Arc<Database>,
    pub worker:Worker,
    pub ai:AiRouter,
    pub sync:SyncService,
}

type CommandResult<T>=Result<T,String>;
fn command_error(error:AppError)->String{error.to_string()}

#[tauri::command]
pub fn bootstrap(state:State<'_,AppState>)->CommandResult<Dashboard>{state.db.dashboard().map_err(command_error)}

#[tauri::command]
pub fn add_source(input:AddSourceInput,state:State<'_,AppState>)->CommandResult<Dashboard>{
    if input.name.trim().is_empty(){return Err("Tên nguồn không được để trống.".into());}
    let url=url::Url::parse(input.url.trim()).map_err(|error|format!("RSS URL không hợp lệ: {error}"))?;
    if !matches!(url.scheme(),"http"|"https"){return Err("RSS URL phải dùng HTTP hoặc HTTPS.".into());}
    state.db.add_source(input.name.trim(),url.as_str()).map_err(command_error)?;
    state.db.dashboard().map_err(command_error)
}

#[tauri::command]
pub async fn refresh_sources(source_id:Option<String>,state:State<'_,AppState>)->CommandResult<Dashboard>{
    let ids=if let Some(id)=source_id{vec![id]}else{state.db.source_ids().map_err(command_error)?};
    for id in ids{state.db.enqueue("refresh_source",serde_json::json!({"sourceId":id}),None).map_err(command_error)?;}
    state.worker.run_available(100).await.map_err(command_error)?;
    state.db.dashboard().map_err(command_error)
}

#[tauri::command]
pub fn remove_source(source_id:String,state:State<'_,AppState>)->CommandResult<Dashboard>{state.db.remove_source(&source_id).map_err(command_error)?;state.db.dashboard().map_err(command_error)}

#[tauri::command]
pub fn save_topic(input:SaveTopicInput,state:State<'_,AppState>)->CommandResult<Dashboard>{
    if input.name.trim().is_empty(){return Err("Tên chủ đề không được để trống.".into());}
    if input.include_terms.is_empty(){return Err("Chủ đề cần ít nhất một từ khóa.".into());}
    state.db.save_topic(&input).map_err(command_error)?;state.db.dashboard().map_err(command_error)
}

#[tauri::command]
pub fn remove_topic(topic_id:String,state:State<'_,AppState>)->CommandResult<Dashboard>{state.db.remove_topic(&topic_id).map_err(command_error)?;state.db.dashboard().map_err(command_error)}

#[tauri::command]
pub fn record_interaction(article_id:String,action:String,state:State<'_,AppState>)->CommandResult<Dashboard>{state.db.record_interaction(&article_id,&action).map_err(command_error)?;state.db.dashboard().map_err(command_error)}

#[tauri::command]
pub async fn open_article(article_id:String,state:State<'_,AppState>)->CommandResult<Article>{state.worker.open_article(&article_id).await.map_err(command_error)}

#[tauri::command]
pub fn search_articles(query:String,state:State<'_,AppState>)->CommandResult<Vec<Article>>{
    let trimmed=query.trim();if trimmed.is_empty(){return Ok(Vec::new());}
    let safe=format!("\"{}\"",trimmed.replace('"',"\"\""));
    state.db.list_articles(Some(&safe),200).map_err(command_error)
}

#[tauri::command]
pub async fn generate_digest_now(state:State<'_,AppState>)->CommandResult<Dashboard>{state.worker.generate_digest().await.map_err(command_error)?;state.db.dashboard().map_err(command_error)}

#[tauri::command]
pub async fn retry_job(job_id:String,state:State<'_,AppState>)->CommandResult<Dashboard>{state.db.retry_job(&job_id).map_err(command_error)?;state.worker.run_available(20).await.map_err(command_error)?;state.db.dashboard().map_err(command_error)}

#[tauri::command]
pub fn save_settings(settings:AppSettings,app:tauri::AppHandle,state:State<'_,AppState>)->CommandResult<Dashboard>{
    state.db.save_settings(&settings).map_err(command_error)?;
    let result=if settings.launch_at_login{app.autolaunch().enable()}else{app.autolaunch().disable()};
    result.map_err(|error|format!("Không thể cập nhật launch-at-login: {error}"))?;
    state.db.dashboard().map_err(command_error)
}

#[tauri::command]
pub fn save_ai_settings(input:AiSettingsInput,state:State<'_,AppState>)->CommandResult<bool>{state.ai.save_configuration(&input).map_err(command_error)?;Ok(true)}

#[tauri::command]
pub async fn test_ai_provider(purpose:String,state:State<'_,AppState>)->CommandResult<String>{state.ai.test(&purpose).await.map_err(command_error)}

#[tauri::command]
pub async fn configure_sync(input:SyncSetupInput,state:State<'_,AppState>)->CommandResult<String>{state.sync.configure(input).await.map_err(command_error)}

#[tauri::command]
pub async fn sync_now(state:State<'_,AppState>)->CommandResult<String>{state.sync.sync_now().await.map_err(command_error)}

