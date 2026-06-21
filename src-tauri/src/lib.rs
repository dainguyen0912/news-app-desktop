mod ai;
mod commands;
mod db;
mod error;
mod ingestion;
mod jobs;
mod models;
mod scheduler;
mod security;
mod sync;

use ai::AiRouter;
use commands::AppState;
use db::Database;
use ingestion::IngestionService;
use jobs::Worker;
use security::SafeHttp;
use std::sync::Arc;
use sync::SyncService;
use tauri::{menu::{Menu,MenuItem},tray::TrayIconBuilder,Manager};

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app,_args,_cwd|show_main_window(app)))
        .plugin(tauri_plugin_log::Builder::new().level(log::LevelFilter::Info).build())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_autostart::Builder::new().build())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .setup(|app| {
            let data_dir=app.path().app_data_dir()?;
            let db=Arc::new(Database::open(&data_dir.join("briefly.db"))?);
            let http=SafeHttp::new()?;
            let ingestion=IngestionService::new(db.clone(),http);
            let ai=AiRouter::new(db.clone())?;
            let sync=SyncService::new(db.clone())?;
            let worker=Worker::new(db.clone(),ingestion,ai.clone(),sync.clone());
            app.manage(AppState{db:db.clone(),worker:worker.clone(),ai,sync});
            build_tray(app)?;
            scheduler::start(app.handle().clone(),db,worker);
            Ok(())
        })
        .on_window_event(|window,event| {
            if let tauri::WindowEvent::CloseRequested{api,..}=event {
                let close_to_tray=window.state::<AppState>().db.settings().map(|settings|settings.close_to_tray).unwrap_or(true);
                if close_to_tray {api.prevent_close();let _=window.hide();}
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::bootstrap,
            commands::add_source,
            commands::refresh_sources,
            commands::remove_source,
            commands::save_topic,
            commands::remove_topic,
            commands::record_interaction,
            commands::open_article,
            commands::search_articles,
            commands::generate_digest_now,
            commands::retry_job,
            commands::save_settings,
            commands::save_ai_settings,
            commands::test_ai_provider,
            commands::configure_sync,
            commands::sync_now,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Briefly");
}

fn build_tray(app:&tauri::App)->tauri::Result<()> {
    let show=MenuItem::with_id(app,"show","Mở Briefly",true,None::<&str>)?;
    let refresh=MenuItem::with_id(app,"refresh","Cập nhật nguồn tin",true,None::<&str>)?;
    let quit=MenuItem::with_id(app,"quit","Thoát hoàn toàn",true,None::<&str>)?;
    let menu=Menu::with_items(app,&[&show,&refresh,&quit])?;
    let mut builder=TrayIconBuilder::new().menu(&menu).show_menu_on_left_click(false).tooltip("Briefly").on_menu_event(|app,event|match event.id().as_ref(){
        "show"=>show_main_window(app),
        "refresh"=>{let handle=app.clone();tauri::async_runtime::spawn(async move{let state=handle.state::<AppState>();if let Ok(ids)=state.db.source_ids(){for id in ids{let _=state.db.enqueue("refresh_source",serde_json::json!({"sourceId":id}),None);}let _=state.worker.run_available(100).await;}});}
        "quit"=>app.exit(0),
        _=>{}
    });
    if let Some(icon)=app.default_window_icon(){builder=builder.icon(icon.clone());}
    builder.build(app)?;
    Ok(())
}

fn show_main_window(app:&tauri::AppHandle){if let Some(window)=app.get_webview_window("main"){let _=window.show();let _=window.unminimize();let _=window.set_focus();}}
