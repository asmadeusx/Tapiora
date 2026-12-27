use axum::{
    Json,
    extract::{Path, State},
};
use chrono::{DateTime, Utc};
use serde_json::{Value, json};
use sqlx::Row;
use uuid::Uuid;

use super::{ApiError, AppState, auth::CurrentUser};

pub async fn list_sessions(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<Json<Value>, ApiError> {
    let rows = sqlx::query(
        "SELECT id, created_at, last_seen_at, expires_at, ip_address, user_agent
         FROM sessions
         WHERE user_id = $1 AND expires_at > now()
         ORDER BY last_seen_at DESC, created_at DESC",
    )
    .bind(user.id)
    .fetch_all(&state.pool)
    .await
    .map_err(ApiError::internal)?;

    let mut data = Vec::with_capacity(rows.len());
    for row in &rows {
        let id: Uuid = row.try_get("id").map_err(ApiError::internal)?;
        data.push(json!({
            "id": id,
            "created_at": row.try_get::<DateTime<Utc>, _>("created_at").map_err(ApiError::internal)?,
            "last_seen_at": row.try_get::<DateTime<Utc>, _>("last_seen_at").map_err(ApiError::internal)?,
            "expires_at": row.try_get::<DateTime<Utc>, _>("expires_at").map_err(ApiError::internal)?,
            "ip_address": row.try_get::<Option<String>, _>("ip_address").map_err(ApiError::internal)?,
            "user_agent": row.try_get::<Option<String>, _>("user_agent").map_err(ApiError::internal)?,
            "is_current": user.session_id == Some(id),
        }));
    }
    Ok(Json(json!({ "data": data })))
}

pub async fn revoke_session(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
) -> Result<Json<Value>, ApiError> {
    let result = sqlx::query("DELETE FROM sessions WHERE id = $1 AND user_id = $2")
        .bind(id)
        .bind(user.id)
        .execute(&state.pool)
        .await
        .map_err(ApiError::internal)?;
    if result.rows_affected() == 0 {
        return Err(ApiError::not_found());
    }
    Ok(Json(json!({
        "data": {
            "message": "Session revoked",
            "revoked_current": user.session_id == Some(id)
        }
    })))
}

pub async fn revoke_other_sessions(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<Json<Value>, ApiError> {
    let result = match user.session_id {
        Some(current_id) => sqlx::query(
            "DELETE FROM sessions WHERE user_id = $1 AND id <> $2 AND expires_at > now()",
        )
        .bind(user.id)
        .bind(current_id)
        .execute(&state.pool)
        .await
        .map_err(ApiError::internal)?,
        None => sqlx::query("DELETE FROM sessions WHERE user_id = $1 AND expires_at > now()")
            .bind(user.id)
            .execute(&state.pool)
            .await
            .map_err(ApiError::internal)?,
    };
    Ok(Json(json!({
        "data": { "revoked": result.rows_affected() }
    })))
}
