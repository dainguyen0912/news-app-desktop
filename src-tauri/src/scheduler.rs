use crate::db::{now,Database};
use crate::error::AppResult;
use crate::jobs::{JobOutcome,Worker};
use chrono::{DateTime,Timelike,Utc};
use chrono_tz::Tz;
use serde_json::json;
use std::sync::Arc;
use std::time::Duration;
use tauri::AppHandle;
use tauri_plugin_notification::NotificationExt;

pub fn start(app:AppHandle,db:Arc<Database>,worker:Worker){
    tauri::async_runtime::spawn(async move{
        loop {
            if let Err(error)=schedule_due_work(&db){tracing::error!(%error,"scheduler planning failed");}
            match worker.run_available(30).await {
                Ok(outcomes) if outcomes.contains(&JobOutcome::DigestCreated)=>{let _=app.notification().builder().title("Bản tin sáng đã sẵn sàng").body("Briefly đã tổng hợp các tin nổi bật theo chủ đề của bạn.").show();}
                Ok(_)=>{}
                Err(error)=>tracing::error!(%error,"background worker failed"),
            }
            tokio::time::sleep(Duration::from_secs(20)).await;
        }
    });
}

fn schedule_due_work(db:&Database)->AppResult<()> {
    let settings=db.settings()?;
    if elapsed_minutes(db.get_setting("last_feed_sweep")?.as_deref())>=settings.refresh_minutes as i64 {
        for source_id in db.source_ids()? {db.enqueue("refresh_source",json!({"sourceId":source_id}),None)?;}
        db.set_setting("last_feed_sweep",&now(),false)?;
    }

    let timezone:Tz=settings.timezone.parse().unwrap_or(chrono_tz::Asia::Ho_Chi_Minh);
    let local=Utc::now().with_timezone(&timezone);
    let last_digest=db.get_setting("last_digest_date")?.unwrap_or_default();
    if local.hour()>=settings.digest_hour && last_digest!=local.date_naive().to_string() {
        db.enqueue("generate_digest",json!({}),None)?;
        // Prevent duplicate scheduling while a digest job is running or retrying.
        db.set_setting("last_digest_date",&local.date_naive().to_string(),false)?;
    }

    if db.get_setting("sync_config")?.is_some() && elapsed_minutes(db.get_setting("last_sync_at")?.as_deref())>=10 {
        db.enqueue("sync",json!({}),None)?;
        db.set_setting("last_sync_at",&now(),false)?;
    }
    Ok(())
}

fn elapsed_minutes(value:Option<&str>)->i64 {
    value.and_then(|raw|DateTime::parse_from_rfc3339(raw).ok()).map(|time|(Utc::now()-time.with_timezone(&Utc)).num_minutes()).unwrap_or(i64::MAX)
}

#[cfg(test)]
mod tests {use super::*;#[test]fn missing_or_invalid_timestamps_are_due(){assert_eq!(elapsed_minutes(None),i64::MAX);assert_eq!(elapsed_minutes(Some("")),i64::MAX);}}

