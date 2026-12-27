use axum::{
    Json,
    extract::{Path, State},
};
use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::{Postgres, Row, Transaction};
use uuid::Uuid;

use super::{ApiError, AppState, auth::CurrentUser};

fn ensure_allowed(user: &CurrentUser) -> Result<(), ApiError> {
    if user.role == "employee" {
        return Err(ApiError::forbidden());
    }
    Ok(())
}

#[derive(Deserialize)]
pub struct CreateInventoryRequest {
    name: String,
    location_id: Option<Uuid>,
    notes: Option<String>,
}

pub async fn create_session(
    State(state): State<AppState>,
    user: CurrentUser,
    Json(req): Json<CreateInventoryRequest>,
) -> Result<Json<Value>, ApiError> {
    ensure_allowed(&user)?;
    user.require_admin()?;
    let name = req.name.trim().to_string();
    if name.is_empty() {
        return Err(ApiError::validation("Inventory name is required"));
    }
    if let Some(location_id) = req.location_id {
        let exists: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM locations WHERE id = $1 AND is_active = true)",
        )
        .bind(location_id)
        .fetch_one(&state.pool)
        .await
        .map_err(ApiError::internal)?;
        if !exists {
            return Err(ApiError::validation("Location not found or inactive"));
        }
    }

    let mut tx = state.pool.begin().await.map_err(ApiError::internal)?;
    let session_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO inventory_sessions (id, name, location_id, notes, created_by)
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(session_id)
    .bind(&name)
    .bind(req.location_id)
    .bind(
        req.notes
            .map(|value| value.trim().to_string())
            .filter(|v| !v.is_empty()),
    )
    .bind(user.id)
    .execute(&mut *tx)
    .await
    .map_err(ApiError::internal)?;

    seed_items(&mut tx, session_id, req.location_id)
        .await
        .map_err(ApiError::internal)?;
    tx.commit().await.map_err(ApiError::internal)?;

    let detail = session_detail(&state, session_id).await?;
    Ok(Json(json!({ "data": detail })))
}

async fn seed_items(
    tx: &mut Transaction<'_, Postgres>,
    session_id: Uuid,
    location_id: Option<Uuid>,
) -> Result<(), sqlx::Error> {
    let sql = if location_id.is_some() {
        "INSERT INTO inventory_items (id, session_id, asset_id, expected_location_id)
         WITH RECURSIVE descendants AS (
            SELECT id FROM locations WHERE id = $2
            UNION ALL
            SELECT l.id FROM locations l JOIN descendants d ON l.parent_id = d.id
         )
         SELECT gen_random_uuid(), $1, a.id, a.location_id
         FROM assets a
         WHERE a.location_id IN (SELECT id FROM descendants)"
    } else {
        "INSERT INTO inventory_items (id, session_id, asset_id, expected_location_id)
         SELECT gen_random_uuid(), $1, a.id, a.location_id FROM assets a"
    };
    let mut query = sqlx::query(sql).bind(session_id);
    if let Some(location_id) = location_id {
        query = query.bind(location_id);
    }
    query.execute(&mut **tx).await?;
    Ok(())
}

async fn session_summary(state: &AppState, session_id: Uuid) -> Result<Option<Value>, ApiError> {
    let row = sqlx::query(
        "SELECT s.id, s.name, s.location_id, l.name AS location_name, s.status, s.notes,
                s.created_by, COALESCE(u.full_name, u.email) AS creator_name,
                s.started_at, s.closed_at,
                (SELECT count(*)::int FROM inventory_items i WHERE i.session_id = s.id) AS total_items,
                (SELECT count(*)::int FROM inventory_items i WHERE i.session_id = s.id AND i.found) AS found_items
         FROM inventory_sessions s
         LEFT JOIN locations l ON l.id = s.location_id
         LEFT JOIN users u ON u.id = s.created_by
         WHERE s.id = $1",
    )
    .bind(session_id)
    .fetch_optional(&state.pool)
    .await
    .map_err(ApiError::internal)?;

    Ok(match row {
        Some(row) => Some(json!({
            "id": row.try_get::<Uuid, _>("id").map_err(ApiError::internal)?,
            "name": row.try_get::<String, _>("name").map_err(ApiError::internal)?,
            "location_id": row.try_get::<Option<Uuid>, _>("location_id").map_err(ApiError::internal)?,
            "location_name": row.try_get::<Option<String>, _>("location_name").map_err(ApiError::internal)?,
            "status": row.try_get::<String, _>("status").map_err(ApiError::internal)?,
            "notes": row.try_get::<Option<String>, _>("notes").map_err(ApiError::internal)?,
            "created_by": row.try_get::<Option<Uuid>, _>("created_by").map_err(ApiError::internal)?,
            "creator_name": row.try_get::<Option<String>, _>("creator_name").map_err(ApiError::internal)?,
            "started_at": row.try_get::<DateTime<Utc>, _>("started_at").map_err(ApiError::internal)?,
            "closed_at": row.try_get::<Option<DateTime<Utc>>, _>("closed_at").map_err(ApiError::internal)?,
            "total_items": row.try_get::<i32, _>("total_items").map_err(ApiError::internal)?,
            "found_items": row.try_get::<i32, _>("found_items").map_err(ApiError::internal)?,
        })),
        None => None,
    })
}

async fn session_items(state: &AppState, session_id: Uuid) -> Result<Vec<Value>, ApiError> {
    let rows = sqlx::query(
        "SELECT i.id, i.asset_id, a.short_code, a.inventory_number, a.name AS asset_name,
                a.type, a.status, li.name AS location_name, le.name AS expected_location_name,
                (a.location_id IS DISTINCT FROM i.expected_location_id) AS moved,
                a.employee_id, e.full_name AS employee_name, i.found, i.scanned_at
         FROM inventory_items i
         JOIN assets a ON a.id = i.asset_id
         LEFT JOIN employees e ON e.id = a.employee_id
         LEFT JOIN locations li ON li.id = a.location_id
         LEFT JOIN locations le ON le.id = i.expected_location_id
         WHERE i.session_id = $1
         ORDER BY i.found ASC, a.short_code ASC",
    )
    .bind(session_id)
    .fetch_all(&state.pool)
    .await
    .map_err(ApiError::internal)?;
    let mut items = Vec::with_capacity(rows.len());
    for row in &rows {
        items.push(json!({
            "id": row.try_get::<Uuid, _>("id").map_err(ApiError::internal)?,
            "asset_id": row.try_get::<Uuid, _>("asset_id").map_err(ApiError::internal)?,
            "short_code": row.try_get::<String, _>("short_code").map_err(ApiError::internal)?,
            "inventory_number": row.try_get::<Option<String>, _>("inventory_number").map_err(ApiError::internal)?,
            "asset_name": row.try_get::<String, _>("asset_name").map_err(ApiError::internal)?,
            "type": row.try_get::<String, _>("type").map_err(ApiError::internal)?,
            "status": row.try_get::<String, _>("status").map_err(ApiError::internal)?,
            "location_name": row.try_get::<Option<String>, _>("location_name").map_err(ApiError::internal)?,
            "expected_location_name": row.try_get::<Option<String>, _>("expected_location_name").map_err(ApiError::internal)?,
            "moved": row.try_get::<bool, _>("moved").map_err(ApiError::internal)?,
            "employee_id": row.try_get::<Option<Uuid>, _>("employee_id").map_err(ApiError::internal)?,
            "employee_name": row.try_get::<Option<String>, _>("employee_name").map_err(ApiError::internal)?,
            "found": row.try_get::<bool, _>("found").map_err(ApiError::internal)?,
            "scanned_at": row.try_get::<Option<DateTime<Utc>>, _>("scanned_at").map_err(ApiError::internal)?,
        }));
    }
    Ok(items)
}

async fn session_detail(state: &AppState, session_id: Uuid) -> Result<Value, ApiError> {
    let mut session = session_summary(state, session_id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    let items = session_items(state, session_id).await?;
    if let Some(object) = session.as_object_mut() {
        object.insert("items".to_string(), Value::Array(items));
    }
    Ok(session)
}

pub async fn list_sessions(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<Json<Value>, ApiError> {
    ensure_allowed(&user)?;
    let rows = sqlx::query(
        "SELECT s.id, s.name, s.location_id, l.name AS location_name, s.status, s.notes,
                s.created_by, COALESCE(u.full_name, u.email) AS creator_name,
                s.started_at, s.closed_at,
                count(i.id)::int AS total_items,
                count(i.id) FILTER (WHERE i.found)::int AS found_items
         FROM inventory_sessions s
         LEFT JOIN locations l ON l.id = s.location_id
         LEFT JOIN users u ON u.id = s.created_by
         LEFT JOIN inventory_items i ON i.session_id = s.id
         GROUP BY s.id, l.name, u.full_name, u.email
         ORDER BY s.started_at DESC",
    )
    .fetch_all(&state.pool)
    .await
    .map_err(ApiError::internal)?;
    let mut data = Vec::with_capacity(rows.len());
    for row in &rows {
        data.push(json!({
            "id": row.try_get::<Uuid, _>("id").map_err(ApiError::internal)?,
            "name": row.try_get::<String, _>("name").map_err(ApiError::internal)?,
            "location_id": row.try_get::<Option<Uuid>, _>("location_id").map_err(ApiError::internal)?,
            "location_name": row.try_get::<Option<String>, _>("location_name").map_err(ApiError::internal)?,
            "status": row.try_get::<String, _>("status").map_err(ApiError::internal)?,
            "notes": row.try_get::<Option<String>, _>("notes").map_err(ApiError::internal)?,
            "creator_name": row.try_get::<Option<String>, _>("creator_name").map_err(ApiError::internal)?,
            "started_at": row.try_get::<DateTime<Utc>, _>("started_at").map_err(ApiError::internal)?,
            "closed_at": row.try_get::<Option<DateTime<Utc>>, _>("closed_at").map_err(ApiError::internal)?,
            "total_items": row.try_get::<i32, _>("total_items").map_err(ApiError::internal)?,
            "found_items": row.try_get::<i32, _>("found_items").map_err(ApiError::internal)?,
        }));
    }
    let total = data.len();
    Ok(Json(json!({ "data": data, "meta": { "total": total } })))
}

pub async fn get_session(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
) -> Result<Json<Value>, ApiError> {
    ensure_allowed(&user)?;
    let detail = session_detail(&state, id).await?;
    Ok(Json(json!({ "data": detail })))
}

#[derive(Deserialize)]
pub struct ScanRequest {
    short_code: String,
}

pub async fn scan_item(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
    Json(req): Json<ScanRequest>,
) -> Result<Json<Value>, ApiError> {
    ensure_allowed(&user)?;
    user.require_admin()?;
    let session_status: Option<String> =
        sqlx::query_scalar("SELECT status FROM inventory_sessions WHERE id = $1")
            .bind(id)
            .fetch_optional(&state.pool)
            .await
            .map_err(ApiError::internal)?;
    let Some(status) = session_status else {
        return Err(ApiError::not_found());
    };
    if status != "active" {
        return Err(ApiError::conflict(
            "INVENTORY_CLOSED",
            "Inventory session is closed",
        ));
    }

    let short_code = req.short_code.trim();
    let item_id: Option<Uuid> = sqlx::query_scalar(
        "SELECT i.id FROM inventory_items i
         JOIN assets a ON a.id = i.asset_id
         WHERE i.session_id = $1
           AND (a.short_code = $2 OR COALESCE(a.inventory_number, '') = $2)",
    )
    .bind(id)
    .bind(short_code)
    .fetch_optional(&state.pool)
    .await
    .map_err(ApiError::internal)?;
    let Some(item_id) = item_id else {
        return Err(ApiError::not_found());
    };

    sqlx::query("UPDATE inventory_items SET found = true, scanned_at = now() WHERE id = $1")
        .bind(item_id)
        .execute(&state.pool)
        .await
        .map_err(ApiError::internal)?;

    let rows = sqlx::query(
        "SELECT i.id, i.asset_id, a.short_code, a.name AS asset_name, i.found, i.scanned_at,
                (a.location_id IS DISTINCT FROM i.expected_location_id) AS moved
         FROM inventory_items i JOIN assets a ON a.id = i.asset_id WHERE i.id = $1",
    )
    .bind(item_id)
    .fetch_one(&state.pool)
    .await
    .map_err(ApiError::internal)?;
    let item = json!({
        "id": rows.try_get::<Uuid, _>("id").map_err(ApiError::internal)?,
        "asset_id": rows.try_get::<Uuid, _>("asset_id").map_err(ApiError::internal)?,
        "short_code": rows.try_get::<String, _>("short_code").map_err(ApiError::internal)?,
        "asset_name": rows.try_get::<String, _>("asset_name").map_err(ApiError::internal)?,
        "found": rows.try_get::<bool, _>("found").map_err(ApiError::internal)?,
        "moved": rows.try_get::<bool, _>("moved").map_err(ApiError::internal)?,
        "scanned_at": rows.try_get::<Option<DateTime<Utc>>, _>("scanned_at").map_err(ApiError::internal)?,
    });
    let session = session_summary(&state, id).await?.unwrap_or(Value::Null);
    Ok(Json(
        json!({ "data": { "item": item, "session": session } }),
    ))
}

pub async fn close_session(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
) -> Result<Json<Value>, ApiError> {
    ensure_allowed(&user)?;
    user.require_admin()?;
    let result = sqlx::query(
        "UPDATE inventory_sessions SET status = 'closed', closed_at = now()
         WHERE id = $1 AND status = 'active'",
    )
    .bind(id)
    .execute(&state.pool)
    .await
    .map_err(ApiError::internal)?;
    if result.rows_affected() == 0 {
        let exists: bool =
            sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM inventory_sessions WHERE id = $1)")
                .bind(id)
                .fetch_one(&state.pool)
                .await
                .map_err(ApiError::internal)?;
        if !exists {
            return Err(ApiError::not_found());
        }
    }
    let detail = session_detail(&state, id).await?;
    Ok(Json(json!({ "data": detail })))
}
