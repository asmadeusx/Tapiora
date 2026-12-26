use axum::{
    Json,
    extract::{Query, State},
};
use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::{Row, postgres::PgRow};
use uuid::Uuid;

use super::{ApiError, AppState, auth::CurrentUser};

#[derive(Deserialize)]
pub struct ListLocationsQuery {
    page: Option<i64>,
    per_page: Option<i64>,
    #[serde(rename = "type")]
    location_type: Option<String>,
}

fn location_json(row: &PgRow) -> Result<Value, sqlx::Error> {
    Ok(json!({
        "id": row.try_get::<Uuid, _>("id")?,
        "parent_id": row.try_get::<Option<Uuid>, _>("parent_id")?,
        "type": row.try_get::<String, _>("type")?,
        "name": row.try_get::<String, _>("name")?,
        "code": row.try_get::<Option<String>, _>("code")?,
        "attrs": row.try_get::<serde_json::Value, _>("attrs")?,
        "notes": row.try_get::<Option<String>, _>("notes")?,
        "is_active": row.try_get::<bool, _>("is_active")?,
        "created_at": row.try_get::<DateTime<Utc>, _>("created_at")?,
        "updated_at": row.try_get::<DateTime<Utc>, _>("updated_at")?,
    }))
}

/// Minimal list endpoint for Slice 2 (departments select). Slice 3 extends locations API.
pub async fn list_locations(
    State(state): State<AppState>,
    _user: CurrentUser,
    Query(params): Query<ListLocationsQuery>,
) -> Result<Json<Value>, ApiError> {
    let per_page = params.per_page.unwrap_or(50).clamp(1, 100);
    let page = params.page.unwrap_or(1).max(1);
    let location_type = params
        .location_type
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());

    let total: i64 =
        sqlx::query_scalar("SELECT count(*) FROM locations WHERE ($1::text IS NULL OR type = $1)")
            .bind(location_type)
            .fetch_one(&state.pool)
            .await
            .map_err(ApiError::internal)?;

    let offset = (page - 1) * per_page;
    let rows = sqlx::query(
        "SELECT id, parent_id, type, name, code, attrs, notes, is_active, created_at, updated_at
         FROM locations
         WHERE ($1::text IS NULL OR type = $1)
         ORDER BY name ASC
         LIMIT $2 OFFSET $3",
    )
    .bind(location_type)
    .bind(per_page)
    .bind(offset)
    .fetch_all(&state.pool)
    .await
    .map_err(ApiError::internal)?;

    let mut data = Vec::with_capacity(rows.len());
    for row in &rows {
        data.push(location_json(row).map_err(ApiError::internal)?);
    }

    Ok(Json(json!({
        "data": data,
        "meta": { "page": page, "per_page": per_page, "total": total }
    })))
}
