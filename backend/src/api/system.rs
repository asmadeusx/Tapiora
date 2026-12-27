use std::path::Path;
use std::time::UNIX_EPOCH;

use axum::{
    Json,
    extract::State,
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};
use chrono::{DateTime, Utc};
use serde_json::{Value, json};
use sqlx::Row;

use super::{ApiError, AppState, auth::CurrentUser};
use crate::infra::metrics;

fn file_age_seconds(path: &Path) -> Option<i64> {
    let metadata = std::fs::metadata(path).ok()?;
    let modified = metadata.modified().ok()?;
    let modified_secs = modified.duration_since(UNIX_EPOCH).ok()?.as_secs() as i64;
    Some(Utc::now().timestamp() - modified_secs)
}

fn read_text_file(path: &Path) -> Option<String> {
    std::fs::read_to_string(path)
        .ok()
        .map(|value| value.trim().chars().take(500).collect::<String>())
        .filter(|value| !value.is_empty())
}

fn backup_status(state: &AppState) -> Value {
    let dir = Path::new(&state.config.backups_dir);
    let last_success = dir.join("last_success");
    let last_drill = dir.join("last_restore_drill");
    let error_file = dir.join("last_backup_error");
    let success_age = file_age_seconds(&last_success);
    let drill_age = file_age_seconds(&last_drill);
    let error = read_text_file(&error_file);
    let stale_after = state.config.backup_stale_hours * 3600;
    let latest_dump_exists = std::fs::read_dir(dir)
        .ok()
        .map(|entries| {
            entries
                .flatten()
                .any(|entry| entry.file_name().to_string_lossy().starts_with("tapiora_"))
        })
        .unwrap_or(false);
    json!({
        "configured": dir.exists(),
        "dir": dir.display().to_string(),
        "last_success_at": success_age.map(|age| Utc::now() - chrono::Duration::seconds(age)),
        "last_success_age_seconds": success_age,
        "last_restore_drill_at": drill_age.map(|age| Utc::now() - chrono::Duration::seconds(age)),
        "last_restore_drill_age_seconds": drill_age,
        "last_error": error,
        "latest_dump_exists": latest_dump_exists,
        "stale_after_hours": state.config.backup_stale_hours,
        "is_stale": success_age.map(|age| age > stale_after).unwrap_or(true),
        "drill_stale": drill_age.map(|age| age > 8 * 86400).unwrap_or(true),
    })
}

pub async fn metrics_endpoint(State(state): State<AppState>) -> Result<Response, ApiError> {
    let db_ok: bool = sqlx::query_scalar("SELECT true")
        .fetch_one(&state.pool)
        .await
        .unwrap_or(false);
    let counts = sqlx::query(
        "SELECT
            (SELECT count(*) FROM assets)::bigint AS assets,
            (SELECT count(*) FROM users)::bigint AS users,
            (SELECT count(*) FROM employees)::bigint AS employees,
            (SELECT count(*) FROM locations)::bigint AS locations,
            (SELECT count(*) FROM licenses)::bigint AS licenses,
            (SELECT count(*) FROM sessions WHERE expires_at > now())::bigint AS sessions,
            (SELECT count(*) FROM error_events WHERE created_at > now() - interval '24 hours')::bigint AS errors_24h",
    )
    .fetch_one(&state.pool)
    .await
    .map_err(ApiError::internal)?;
    let backup = backup_status(&state);
    let success_age = backup
        .get("last_success_age_seconds")
        .and_then(Value::as_i64)
        .map(|age| Utc::now().timestamp() - age)
        .unwrap_or(0);
    let drill_age = backup
        .get("last_restore_drill_age_seconds")
        .and_then(Value::as_i64)
        .map(|age| Utc::now().timestamp() - age)
        .unwrap_or(0);

    let mut body = String::new();
    body.push_str("# HELP tapiora_up Backend availability.\n# TYPE tapiora_up gauge\n");
    body.push_str(&format!("tapiora_up {}\n", if db_ok { 1 } else { 0 }));
    body.push_str(
        "# HELP tapiora_build_info Build information.\n# TYPE tapiora_build_info gauge\n",
    );
    body.push_str(&format!(
        "tapiora_build_info{{version=\"{}\"}} 1\n",
        env!("CARGO_PKG_VERSION")
    ));
    body.push_str("# HELP tapiora_start_time_seconds Unix start time.\n# TYPE tapiora_start_time_seconds gauge\n");
    body.push_str(&format!(
        "tapiora_start_time_seconds {}\n",
        metrics::started_unix()
    ));
    body.push_str(
        "# HELP tapiora_uptime_seconds Process uptime.\n# TYPE tapiora_uptime_seconds gauge\n",
    );
    body.push_str(&format!(
        "tapiora_uptime_seconds {}\n",
        metrics::uptime_seconds()
    ));
    body.push_str(&metrics::render_prometheus_http());
    body.push_str(
        "# HELP tapiora_db_entities_count Entity counts.\n# TYPE tapiora_db_entities_count gauge\n",
    );
    for key in [
        "assets",
        "users",
        "employees",
        "locations",
        "licenses",
        "sessions",
        "errors_24h",
    ] {
        let value: i64 = counts.try_get(key).unwrap_or(0);
        body.push_str(&format!(
            "tapiora_db_entities_count{{entity=\"{key}\"}} {value}\n"
        ));
    }
    body.push_str("# HELP tapiora_backups_last_success_timestamp_seconds Last successful backup unix time.\n# TYPE tapiora_backups_last_success_timestamp_seconds gauge\n");
    body.push_str(&format!(
        "tapiora_backups_last_success_timestamp_seconds {success_age}\n"
    ));
    body.push_str("# HELP tapiora_backups_last_restore_drill_timestamp_seconds Last restore drill unix time.\n# TYPE tapiora_backups_last_restore_drill_timestamp_seconds gauge\n");
    body.push_str(&format!(
        "tapiora_backups_last_restore_drill_timestamp_seconds {drill_age}\n"
    ));
    body.push_str("# HELP tapiora_backups_stale Backup is older than configured threshold.\n# TYPE tapiora_backups_stale gauge\n");
    body.push_str(&format!(
        "tapiora_backups_stale {}\n",
        if backup
            .get("is_stale")
            .and_then(Value::as_bool)
            .unwrap_or(true)
        {
            1
        } else {
            0
        }
    ));

    Ok((
        StatusCode::OK,
        [(
            header::CONTENT_TYPE,
            "text/plain; version=0.0.4; charset=utf-8",
        )],
        body,
    )
        .into_response())
}

pub async fn system_health(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<Json<Value>, ApiError> {
    user.require_admin()?;
    let db_row = sqlx::query(
        "SELECT current_database() AS db_name,
                pg_database_size(current_database())::bigint AS db_size_bytes,
                (SELECT count(*) FROM assets)::bigint AS assets,
                (SELECT count(*) FROM users)::bigint AS users,
                (SELECT count(*) FROM employees)::bigint AS employees,
                (SELECT count(*) FROM locations)::bigint AS locations,
                (SELECT count(*) FROM licenses)::bigint AS licenses,
                (SELECT count(*) FROM sessions WHERE expires_at > now())::bigint AS active_sessions,
                (SELECT count(*) FROM api_tokens WHERE revoked_at IS NULL)::bigint AS active_tokens,
                (SELECT count(*) FROM error_events WHERE created_at > now() - interval '24 hours')::bigint AS errors_24h",
    )
    .fetch_one(&state.pool)
    .await
    .map_err(ApiError::internal)?;

    let error_rows = sqlx::query(
        "SELECT id, request_id, method, path, status, created_at
         FROM error_events ORDER BY created_at DESC LIMIT 20",
    )
    .fetch_all(&state.pool)
    .await
    .map_err(ApiError::internal)?;
    let mut recent_errors = Vec::with_capacity(error_rows.len());
    for row in &error_rows {
        recent_errors.push(json!({
            "id": row.try_get::<uuid::Uuid, _>("id").map_err(ApiError::internal)?,
            "request_id": row.try_get::<String, _>("request_id").map_err(ApiError::internal)?,
            "method": row.try_get::<String, _>("method").map_err(ApiError::internal)?,
            "path": row.try_get::<String, _>("path").map_err(ApiError::internal)?,
            "status": row.try_get::<i32, _>("status").map_err(ApiError::internal)?,
            "created_at": row.try_get::<DateTime<Utc>, _>("created_at").map_err(ApiError::internal)?,
        }));
    }

    let db_name: String = db_row.try_get("db_name").map_err(ApiError::internal)?;
    Ok(Json(json!({
        "data": {
            "version": env!("CARGO_PKG_VERSION"),
            "uptime_seconds": metrics::uptime_seconds(),
            "started_at": metrics::started_unix(),
            "database": {
                "name": db_name,
                "size_bytes": db_row.try_get::<i64, _>("db_size_bytes").map_err(ApiError::internal)?,
                "assets": db_row.try_get::<i64, _>("assets").map_err(ApiError::internal)?,
                "users": db_row.try_get::<i64, _>("users").map_err(ApiError::internal)?,
                "employees": db_row.try_get::<i64, _>("employees").map_err(ApiError::internal)?,
                "locations": db_row.try_get::<i64, _>("locations").map_err(ApiError::internal)?,
                "licenses": db_row.try_get::<i64, _>("licenses").map_err(ApiError::internal)?,
                "active_sessions": db_row.try_get::<i64, _>("active_sessions").map_err(ApiError::internal)?,
                "active_tokens": db_row.try_get::<i64, _>("active_tokens").map_err(ApiError::internal)?,
                "errors_24h": db_row.try_get::<i64, _>("errors_24h").map_err(ApiError::internal)?,
            },
            "backup": backup_status(&state),
            "sentry_configured": state.config.sentry_dsn.is_some(),
            "http": metrics::snapshot_json(),
            "recent_errors": recent_errors,
        }
    })))
}

pub async fn backup_health(state: &AppState) -> Value {
    backup_status(state)
}
