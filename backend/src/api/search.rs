use axum::{
    Json,
    extract::{Query, State},
};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::Row;
use uuid::Uuid;

use super::{ApiError, AppState, auth::CurrentUser};

#[derive(Deserialize)]
pub struct SearchQuery {
    q: Option<String>,
}

pub async fn global_search(
    State(state): State<AppState>,
    user: CurrentUser,
    Query(params): Query<SearchQuery>,
) -> Result<Json<Value>, ApiError> {
    if user.role == "employee" {
        return Err(ApiError::forbidden());
    }
    let query = params.q.unwrap_or_default().trim().to_string();
    if query.is_empty() {
        return Ok(Json(json!({
            "data": { "assets": [], "employees": [], "locations": [] }
        })));
    }
    let pattern = format!("%{query}%");

    let asset_rows = sqlx::query(
        "SELECT a.id, a.short_code, a.name, a.inventory_number, a.serial_number,
                l.name AS location_name
         FROM assets a JOIN locations l ON l.id = a.location_id
         WHERE a.short_code ILIKE $1
            OR COALESCE(a.inventory_number, '') ILIKE $1
            OR COALESCE(a.serial_number, '') ILIKE $1
            OR a.name ILIKE $1
         ORDER BY a.short_code ASC
         LIMIT 8",
    )
    .bind(&pattern)
    .fetch_all(&state.pool)
    .await
    .map_err(ApiError::internal)?;
    let assets: Vec<Value> = asset_rows
        .iter()
        .map(|row| {
            Ok(json!({
                "id": row.try_get::<Uuid, _>("id").map_err(ApiError::internal)?,
                "short_code": row.try_get::<String, _>("short_code").map_err(ApiError::internal)?,
                "name": row.try_get::<String, _>("name").map_err(ApiError::internal)?,
                "inventory_number": row.try_get::<Option<String>, _>("inventory_number").map_err(ApiError::internal)?,
                "serial_number": row.try_get::<Option<String>, _>("serial_number").map_err(ApiError::internal)?,
                "location_name": row.try_get::<String, _>("location_name").map_err(ApiError::internal)?,
            }))
        })
        .collect::<Result<Vec<_>, ApiError>>()?;

    let employee_rows = sqlx::query(
        "SELECT id, full_name, position, tab_number FROM employees
         WHERE is_active = true
           AND (full_name ILIKE $1 OR COALESCE(position, '') ILIKE $1
                OR COALESCE(tab_number, '') ILIKE $1 OR COALESCE(email, '') ILIKE $1)
         ORDER BY full_name ASC LIMIT 8",
    )
    .bind(&pattern)
    .fetch_all(&state.pool)
    .await
    .map_err(ApiError::internal)?;
    let employees: Vec<Value> = employee_rows
        .iter()
        .map(|row| {
            Ok(json!({
                "id": row.try_get::<Uuid, _>("id").map_err(ApiError::internal)?,
                "full_name": row.try_get::<String, _>("full_name").map_err(ApiError::internal)?,
                "position": row.try_get::<Option<String>, _>("position").map_err(ApiError::internal)?,
                "tab_number": row.try_get::<Option<String>, _>("tab_number").map_err(ApiError::internal)?,
            }))
        })
        .collect::<Result<Vec<_>, ApiError>>()?;

    let location_rows = sqlx::query(
        "SELECT id, name, type, code FROM locations
         WHERE is_active = true
           AND (name ILIKE $1 OR COALESCE(code, '') ILIKE $1)
         ORDER BY type ASC, name ASC LIMIT 8",
    )
    .bind(&pattern)
    .fetch_all(&state.pool)
    .await
    .map_err(ApiError::internal)?;
    let locations: Vec<Value> = location_rows
        .iter()
        .map(|row| {
            Ok(json!({
                "id": row.try_get::<Uuid, _>("id").map_err(ApiError::internal)?,
                "name": row.try_get::<String, _>("name").map_err(ApiError::internal)?,
                "type": row.try_get::<String, _>("type").map_err(ApiError::internal)?,
                "code": row.try_get::<Option<String>, _>("code").map_err(ApiError::internal)?,
            }))
        })
        .collect::<Result<Vec<_>, ApiError>>()?;

    Ok(Json(json!({
        "data": { "assets": assets, "employees": employees, "locations": locations }
    })))
}
