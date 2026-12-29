use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};

use anyhow::Result;
use chrono::Utc;
use serde_json::{json, Value};
use sqlx::Row;
use uuid::Uuid;

use crate::{domain::BackgroundTask, state::AppState};

pub async fn create_task(
    state: &AppState,
    task_type: &str,
    target_id: &str,
    target_name: &str,
    stage_message: &str,
    cancellable: bool,
    retryable: bool,
    payload: &Value,
) -> Result<BackgroundTask> {
    let id = format!("task_{}", Uuid::new_v4().simple());
    let now = Utc::now().to_rfc3339();
    let payload_str = serde_json::to_string(payload).unwrap_or_else(|_| "{}".to_string());

    sqlx::query(
        "INSERT INTO background_tasks (
            id, task_type, target_id, target_name, status, stage, stage_message,
            progress_percent, completed_items, total_items, current_item,
            logs_text, error_detail, cancellable, retryable, payload_json,
            started_at, updated_at, finished_at
         ) VALUES (?, ?, ?, ?, 'queued', 'queued', ?, NULL, 0, 0, '', ?, '', ?, ?, ?, ?, ?, NULL)",
    )
    .bind(&id)
    .bind(task_type)
    .bind(target_id)
    .bind(target_name)
    .bind(stage_message)
    .bind(format!("[{}] 任务已创建并进入队列：{}\n", now, stage_message))
    .bind(i64::from(cancellable))
    .bind(i64::from(retryable))
    .bind(&payload_str)
    .bind(&now)
    .bind(&now)
    .execute(&state.storage.pool)
    .await?;

    state
        .task_cancel_flags
        .insert(id.clone(), Arc::new(AtomicBool::new(false)));

    notify_task_change(state, &id);
    get_task(state, &id)
        .await?
        .ok_or_else(|| anyhow::anyhow!("created task missing"))
}

pub fn is_task_cancelled(state: &AppState, task_id: &str) -> bool {
    state
        .task_cancel_flags
        .get(task_id)
        .map(|f| f.load(Ordering::Relaxed))
        .unwrap_or(false)
}

pub async fn update_task_stage(
    state: &AppState,
    task_id: &str,
    status: &str,
    stage: &str,
    stage_message: &str,
    progress_percent: Option<i64>,
    completed_items: i64,
    total_items: i64,
    current_item: &str,
    log_line: Option<&str>,
) -> Result<()> {
    let now = Utc::now().to_rfc3339();
    let appended = log_line
        .map(|l| format!("[{}] {}\n", now, l.trim_end()))
        .unwrap_or_default();

    sqlx::query(
        "UPDATE background_tasks
         SET status = ?,
             stage = ?,
             stage_message = ?,
             progress_percent = ?,
             completed_items = ?,
             total_items = ?,
             current_item = ?,
             logs_text = logs_text || ?,
             updated_at = ?
         WHERE id = ? AND status NOT IN ('cancelled')",
    )
    .bind(status)
    .bind(stage)
    .bind(stage_message)
    .bind(progress_percent)
    .bind(completed_items)
    .bind(total_items)
    .bind(current_item)
    .bind(appended)
    .bind(&now)
    .bind(task_id)
    .execute(&state.storage.pool)
    .await?;

    notify_task_change(state, task_id);
    Ok(())
}

pub async fn append_task_log(state: &AppState, task_id: &str, raw_chunk: &str) -> Result<()> {
    if raw_chunk.is_empty() {
        return Ok(());
    }
    let now = Utc::now().to_rfc3339();
    // Cap retained log size at ~512KB so long pip logs don't bloat SQLite
    sqlx::query(
        "UPDATE background_tasks
         SET logs_text = CASE
               WHEN length(logs_text) > 524288 THEN substr(logs_text, -393216) || ?
               ELSE logs_text || ?
             END,
             updated_at = ?
         WHERE id = ?",
    )
    .bind(raw_chunk)
    .bind(raw_chunk)
    .bind(&now)
    .bind(task_id)
    .execute(&state.storage.pool)
    .await?;

    notify_task_change(state, task_id);
    Ok(())
}

pub async fn finish_task_succeeded(
    state: &AppState,
    task_id: &str,
    summary_message: &str,
) -> Result<()> {
    let now = Utc::now().to_rfc3339();
    let line = format!("[{}] ✔ {}\n", now, summary_message);

    sqlx::query(
        "UPDATE background_tasks
         SET status = 'succeeded',
             stage = 'completed',
             stage_message = ?,
             current_item = '',
             cancellable = 0,
             retryable = 0,
             logs_text = logs_text || ?,
             updated_at = ?,
             finished_at = ?
         WHERE id = ? AND status != 'cancelled'",
    )
    .bind(summary_message)
    .bind(line)
    .bind(&now)
    .bind(&now)
    .bind(task_id)
    .execute(&state.storage.pool)
    .await?;

    state.task_cancel_flags.remove(task_id);
    notify_task_change(state, task_id);
    Ok(())
}

pub async fn finish_task_failed(
    state: &AppState,
    task_id: &str,
    stage_message: &str,
    error_detail: &str,
) -> Result<()> {
    let now = Utc::now().to_rfc3339();
    let line = format!("[{}] ✖ {}: {}\n", now, stage_message, error_detail);

    sqlx::query(
        "UPDATE background_tasks
         SET status = 'failed',
             stage = 'failed',
             stage_message = ?,
             error_detail = ?,
             cancellable = 0,
             logs_text = logs_text || ?,
             updated_at = ?,
             finished_at = ?
         WHERE id = ? AND status != 'cancelled'",
    )
    .bind(stage_message)
    .bind(error_detail)
    .bind(line)
    .bind(&now)
    .bind(&now)
    .bind(task_id)
    .execute(&state.storage.pool)
    .await?;

    state.task_cancel_flags.remove(task_id);
    notify_task_change(state, task_id);
    Ok(())
}

pub async fn cancel_task(state: &AppState, task_id: &str) -> Result<Option<BackgroundTask>> {
    if let Some(flag) = state.task_cancel_flags.get(task_id) {
        flag.store(true, Ordering::Relaxed);
    }
    let now = Utc::now().to_rfc3339();
    let line = format!("[{}] ⚠ 用户请求取消任务，已触发中止与清理策略\n", now);

    sqlx::query(
        "UPDATE background_tasks
         SET status = 'cancelled',
             stage = 'cancelled',
             stage_message = '任务已被用户取消',
             cancellable = 0,
             logs_text = logs_text || ?,
             updated_at = ?,
             finished_at = ?
         WHERE id = ? AND status IN ('queued', 'running', 'waiting_confirm')",
    )
    .bind(line)
    .bind(&now)
    .bind(&now)
    .bind(task_id)
    .execute(&state.storage.pool)
    .await?;

    notify_task_change(state, task_id);
    get_task(state, task_id).await
}

pub async fn list_tasks(
    state: &AppState,
    status_filter: Option<&str>,
    archived_filter: Option<&str>,
    limit: i64,
) -> Result<Vec<BackgroundTask>> {
    let arch_clause = match archived_filter.unwrap_or("all") {
        "active" | "false" | "0" => "archived = 0",
        "archived" | "true" | "1" => "archived = 1",
        _ => "1 = 1",
    };

    let rows = if let Some(st) = status_filter.filter(|s| !s.is_empty() && *s != "all") {
        let sql = format!(
            "SELECT * FROM background_tasks WHERE {arch_clause} AND status = ? ORDER BY updated_at DESC LIMIT ?"
        );
        sqlx::query(&sql)
            .bind(st)
            .bind(limit.clamp(1, 200))
            .fetch_all(&state.storage.pool)
            .await?
    } else {
        let sql = format!(
            "SELECT * FROM background_tasks WHERE {arch_clause} ORDER BY updated_at DESC LIMIT ?"
        );
        sqlx::query(&sql)
            .bind(limit.clamp(1, 200))
            .fetch_all(&state.storage.pool)
            .await?
    };

    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        out.push(map_task_row(&r)?);
    }
    Ok(out)
}

pub async fn archive_task(
    state: &AppState,
    task_id: &str,
    archived: bool,
) -> Result<Option<BackgroundTask>> {
    let now = Utc::now().to_rfc3339();
    sqlx::query("UPDATE background_tasks SET archived = ?, updated_at = ? WHERE id = ?")
        .bind(i64::from(archived))
        .bind(&now)
        .bind(task_id)
        .execute(&state.storage.pool)
        .await?;

    notify_task_change(state, task_id);
    get_task(state, task_id).await
}

pub async fn archive_completed_tasks(state: &AppState) -> Result<u64> {
    let now = Utc::now().to_rfc3339();
    let res = sqlx::query(
        "UPDATE background_tasks
         SET archived = 1, updated_at = ?
         WHERE archived = 0 AND status IN ('succeeded', 'failed', 'cancelled', 'unknown')",
    )
    .bind(&now)
    .execute(&state.storage.pool)
    .await?;

    if res.rows_affected() > 0 {
        notify_task_change(state, "bulk_archive");
    }
    Ok(res.rows_affected())
}

pub async fn get_task(state: &AppState, task_id: &str) -> Result<Option<BackgroundTask>> {
    let row = sqlx::query("SELECT * FROM background_tasks WHERE id = ?")
        .bind(task_id)
        .fetch_optional(&state.storage.pool)
        .await?;

    match row {
        Some(r) => Ok(Some(map_task_row(&r)?)),
        None => Ok(None),
    }
}

fn map_task_row(r: &sqlx::sqlite::SqliteRow) -> Result<BackgroundTask> {
    let payload_str: String = r.try_get("payload_json")?;
    Ok(BackgroundTask {
        id: r.try_get("id")?,
        task_type: r.try_get("task_type")?,
        target_id: r.try_get("target_id")?,
        target_name: r.try_get("target_name")?,
        status: r.try_get("status")?,
        stage: r.try_get("stage")?,
        stage_message: r.try_get("stage_message")?,
        progress_percent: r.try_get("progress_percent")?,
        completed_items: r.try_get("completed_items")?,
        total_items: r.try_get("total_items")?,
        current_item: r.try_get("current_item")?,
        logs_text: r.try_get("logs_text")?,
        error_detail: r.try_get("error_detail")?,
        cancellable: r.try_get::<i64, _>("cancellable")? != 0,
        retryable: r.try_get::<i64, _>("retryable")? != 0,
        payload: serde_json::from_str(&payload_str).unwrap_or_else(|_| json!({})),
        started_at: r.try_get("started_at")?,
        updated_at: r.try_get("updated_at")?,
        finished_at: r.try_get("finished_at")?,
        archived: r.try_get::<i64, _>("archived").unwrap_or(0) != 0,
    })
}

fn notify_task_change(state: &AppState, task_id: &str) {
    let _ = state.task_events_tx.send(
        json!({
            "task_id": task_id,
            "ts": Utc::now().to_rfc3339(),
        })
        .to_string(),
    );
}
