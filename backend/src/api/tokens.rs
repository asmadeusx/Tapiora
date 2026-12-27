use axum::{
    Json,
    extract::{Path, State},
};
use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::Row;
use uuid::Uuid;

use super::{
    ApiError, AppState,
    auth::{CurrentUser, hash_token, random_token},
};

pub async fn list_tokens(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<Json<Value>, ApiError> {
    user.require_admin()?;
    let rows = sqlx::query(
        "SELECT id, user_id, name, created_at, last_used_at, revoked_at
         FROM api_tokens ORDER BY created_at DESC",
    )
    .fetch_all(&state.pool)
    .await
    .map_err(ApiError::internal)?;
    let mut data = Vec::with_capacity(rows.len());
    for row in &rows {
        data.push(json!({
            "id": row.try_get::<Uuid, _>("id").map_err(ApiError::internal)?,
            "user_id": row.try_get::<Uuid, _>("user_id").map_err(ApiError::internal)?,
            "name": row.try_get::<String, _>("name").map_err(ApiError::internal)?,
            "created_at": row.try_get::<DateTime<Utc>, _>("created_at").map_err(ApiError::internal)?,
            "last_used_at": row.try_get::<Option<DateTime<Utc>>, _>("last_used_at").map_err(ApiError::internal)?,
            "revoked_at": row.try_get::<Option<DateTime<Utc>>, _>("revoked_at").map_err(ApiError::internal)?,
        }));
    }
    Ok(Json(json!({ "data": data })))
}

#[derive(Deserialize)]
pub struct CreateTokenRequest {
    name: String,
}

pub async fn create_token(
    State(state): State<AppState>,
    user: CurrentUser,
    Json(req): Json<CreateTokenRequest>,
) -> Result<Json<Value>, ApiError> {
    user.require_admin()?;
    let name = req.name.trim().to_string();
    if name.is_empty() {
        return Err(ApiError::validation("Token name is required"));
    }
    let token = format!("tp_{}", random_token());
    let token_hash = hash_token(&token);
    let id = Uuid::now_v7();
    sqlx::query("INSERT INTO api_tokens (id, user_id, name, token_hash) VALUES ($1, $2, $3, $4)")
        .bind(id)
        .bind(user.id)
        .bind(&name)
        .bind(token_hash)
        .execute(&state.pool)
        .await
        .map_err(ApiError::internal)?;
    sqlx::query(
        "INSERT INTO events (id, entity_type, entity_id, event_type, actor_id, payload)
         VALUES ($1, 'api_token', $2, 'created', $3, $4)",
    )
    .bind(Uuid::now_v7())
    .bind(id)
    .bind(user.id)
    .bind(json!({ "name": name }))
    .execute(&state.pool)
    .await
    .map_err(ApiError::internal)?;

    Ok(Json(json!({
        "data": { "id": id, "name": name, "token": token, "created_at": Utc::now() }
    })))
}

pub async fn revoke_token(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
) -> Result<Json<Value>, ApiError> {
    user.require_admin()?;
    let result = sqlx::query(
        "UPDATE api_tokens SET revoked_at = now() WHERE id = $1 AND revoked_at IS NULL",
    )
    .bind(id)
    .execute(&state.pool)
    .await
    .map_err(ApiError::internal)?;
    if result.rows_affected() == 0 {
        return Err(ApiError::not_found());
    }
    sqlx::query(
        "INSERT INTO events (id, entity_type, entity_id, event_type, actor_id, payload)
         VALUES ($1, 'api_token', $2, 'revoked', $3, '{}'::jsonb)",
    )
    .bind(Uuid::now_v7())
    .bind(id)
    .bind(user.id)
    .execute(&state.pool)
    .await
    .map_err(ApiError::internal)?;
    Ok(Json(json!({ "data": { "message": "Token revoked" } })))
}
