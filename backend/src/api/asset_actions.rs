use axum::{
    Json,
    extract::{Path, State},
};
use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::{Postgres, Row, Transaction};
use uuid::Uuid;

use super::{
    ApiError, AppState,
    assets::{ensure_asset_visible, fetch_asset},
    auth::CurrentUser,
};

struct AssetState {
    status: String,
    location_id: Uuid,
    employee_id: Option<Uuid>,
    department_id: Option<Uuid>,
}

async fn load_asset_state(state: &AppState, id: Uuid) -> Result<AssetState, ApiError> {
    let row = sqlx::query(
        "SELECT status, location_id, employee_id, department_id FROM assets WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(&state.pool)
    .await
    .map_err(ApiError::internal)?
    .ok_or_else(ApiError::not_found)?;

    let status: String = row.try_get("status").map_err(ApiError::internal)?;
    if status == "written_off" {
        return Err(ApiError::conflict(
            "ASSET_WRITTEN_OFF",
            "Written-off asset is terminal and cannot be changed",
        ));
    }
    Ok(AssetState {
        status,
        location_id: row.try_get("location_id").map_err(ApiError::internal)?,
        employee_id: row.try_get("employee_id").map_err(ApiError::internal)?,
        department_id: row.try_get("department_id").map_err(ApiError::internal)?,
    })
}

async fn ensure_location_active(state: &AppState, id: Uuid) -> Result<(), ApiError> {
    let exists: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM locations WHERE id = $1 AND is_active = true)",
    )
    .bind(id)
    .fetch_one(&state.pool)
    .await
    .map_err(ApiError::internal)?;
    if !exists {
        return Err(ApiError::validation("Location not found or inactive"));
    }
    Ok(())
}

async fn employee_info(
    state: &AppState,
    employee_id: Uuid,
) -> Result<(String, Option<Uuid>), ApiError> {
    let row = sqlx::query(
        "SELECT full_name, department_id FROM employees WHERE id = $1 AND is_active = true",
    )
    .bind(employee_id)
    .fetch_optional(&state.pool)
    .await
    .map_err(ApiError::internal)?
    .ok_or_else(|| ApiError::validation("Employee not found or inactive"))?;
    Ok((
        row.try_get("full_name").map_err(ApiError::internal)?,
        row.try_get("department_id").map_err(ApiError::internal)?,
    ))
}

async fn department_name(state: &AppState, department_id: Uuid) -> Result<String, ApiError> {
    let name: Option<String> = sqlx::query_scalar(
        "SELECT name FROM locations WHERE id = $1 AND type = 'department' AND is_active = true",
    )
    .bind(department_id)
    .fetch_optional(&state.pool)
    .await
    .map_err(ApiError::internal)?;
    name.ok_or_else(|| ApiError::validation("Department not found or inactive"))
}

async fn default_location_for_employee(
    state: &AppState,
    employee_id: Uuid,
    department_id: Option<Uuid>,
) -> Result<Option<Uuid>, ApiError> {
    let by_attrs: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM locations
         WHERE type = 'workplace' AND is_active = true AND attrs->>'employee_id' = $1
         ORDER BY name LIMIT 1",
    )
    .bind(employee_id.to_string())
    .fetch_optional(&state.pool)
    .await
    .map_err(ApiError::internal)?;
    if by_attrs.is_some() {
        return Ok(by_attrs);
    }
    if let Some(department_id) = department_id {
        let by_department: Option<Uuid> = sqlx::query_scalar(
            "WITH RECURSIVE descendants AS (
                SELECT id FROM locations WHERE id = $1
                UNION ALL
                SELECT l.id FROM locations l JOIN descendants d ON l.parent_id = d.id
             )
             SELECT l.id FROM descendants d JOIN locations l ON l.id = d.id
             WHERE l.type = 'workplace' AND l.is_active = true
             ORDER BY l.name LIMIT 1",
        )
        .bind(department_id)
        .fetch_optional(&state.pool)
        .await
        .map_err(ApiError::internal)?;
        if by_department.is_some() {
            return Ok(by_department);
        }
    }
    Ok(None)
}

async fn close_open_assignments(
    tx: &mut Transaction<'_, Postgres>,
    asset_id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE assignments SET returned_at = now()
         WHERE asset_id = $1 AND returned_at IS NULL",
    )
    .bind(asset_id)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

async fn insert_event(
    tx: &mut Transaction<'_, Postgres>,
    asset_id: Uuid,
    actor_id: Uuid,
    event_type: &str,
    payload: Value,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO events (id, entity_type, entity_id, event_type, actor_id, payload)
         VALUES ($1, 'asset', $2, $3, $4, $5)",
    )
    .bind(Uuid::now_v7())
    .bind(asset_id)
    .bind(event_type)
    .bind(actor_id)
    .bind(payload)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

fn normalize_optional(value: Option<String>) -> Option<String> {
    value
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

#[derive(Deserialize)]
pub struct AssignRequest {
    employee_id: Uuid,
    location_id: Option<Uuid>,
    reason: Option<String>,
}

pub async fn assign(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
    Json(req): Json<AssignRequest>,
) -> Result<Json<Value>, ApiError> {
    user.require_admin()?;
    let asset = load_asset_state(&state, id).await?;
    let (employee_name, employee_department) = employee_info(&state, req.employee_id).await?;

    let location_id = match req.location_id {
        Some(location_id) => {
            ensure_location_active(&state, location_id).await?;
            location_id
        }
        None => default_location_for_employee(&state, req.employee_id, employee_department)
            .await?
            .unwrap_or(asset.location_id),
    };
    let reason = normalize_optional(req.reason);

    let mut tx = state.pool.begin().await.map_err(ApiError::internal)?;
    sqlx::query(
        "UPDATE assets
         SET employee_id = $1, department_id = NULL, location_id = $2,
             status = 'in_use', updated_at = now()
         WHERE id = $3",
    )
    .bind(req.employee_id)
    .bind(location_id)
    .bind(id)
    .execute(&mut *tx)
    .await
    .map_err(ApiError::internal)?;

    close_open_assignments(&mut tx, id)
        .await
        .map_err(ApiError::internal)?;

    sqlx::query(
        "INSERT INTO assignments (id, asset_id, employee_id, department_id, location_id, reason)
         VALUES ($1, $2, $3, NULL, $4, $5)",
    )
    .bind(Uuid::now_v7())
    .bind(id)
    .bind(req.employee_id)
    .bind(location_id)
    .bind(&reason)
    .execute(&mut *tx)
    .await
    .map_err(ApiError::internal)?;

    insert_event(
        &mut tx,
        id,
        user.id,
        "assigned",
        json!({
            "employee_id": req.employee_id,
            "employee_name": employee_name,
            "location_id": location_id,
            "reason": reason,
            "previous_employee_id": asset.employee_id,
            "previous_department_id": asset.department_id,
            "previous_location_id": asset.location_id,
        }),
    )
    .await
    .map_err(ApiError::internal)?;

    tx.commit().await.map_err(ApiError::internal)?;
    let asset = fetch_asset(&state, id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    Ok(Json(json!({ "data": asset })))
}

#[derive(Deserialize)]
pub struct AssignDepartmentRequest {
    department_id: Uuid,
    location_id: Option<Uuid>,
    reason: Option<String>,
}

pub async fn assign_department(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
    Json(req): Json<AssignDepartmentRequest>,
) -> Result<Json<Value>, ApiError> {
    user.require_admin()?;
    let asset = load_asset_state(&state, id).await?;
    let dept_name = department_name(&state, req.department_id).await?;
    let location_id = match req.location_id {
        Some(location_id) => {
            ensure_location_active(&state, location_id).await?;
            location_id
        }
        None => asset.location_id,
    };
    let reason = normalize_optional(req.reason);

    let mut tx = state.pool.begin().await.map_err(ApiError::internal)?;
    sqlx::query(
        "UPDATE assets
         SET employee_id = NULL, department_id = $1, location_id = $2,
             status = 'in_use', updated_at = now()
         WHERE id = $3",
    )
    .bind(req.department_id)
    .bind(location_id)
    .bind(id)
    .execute(&mut *tx)
    .await
    .map_err(ApiError::internal)?;

    close_open_assignments(&mut tx, id)
        .await
        .map_err(ApiError::internal)?;

    sqlx::query(
        "INSERT INTO assignments (id, asset_id, employee_id, department_id, location_id, reason)
         VALUES ($1, $2, NULL, $3, $4, $5)",
    )
    .bind(Uuid::now_v7())
    .bind(id)
    .bind(req.department_id)
    .bind(location_id)
    .bind(&reason)
    .execute(&mut *tx)
    .await
    .map_err(ApiError::internal)?;

    insert_event(
        &mut tx,
        id,
        user.id,
        "assigned_department",
        json!({
            "department_id": req.department_id,
            "department_name": dept_name,
            "location_id": location_id,
            "reason": reason,
            "previous_employee_id": asset.employee_id,
            "previous_department_id": asset.department_id,
            "previous_location_id": asset.location_id,
        }),
    )
    .await
    .map_err(ApiError::internal)?;

    tx.commit().await.map_err(ApiError::internal)?;
    let asset = fetch_asset(&state, id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    Ok(Json(json!({ "data": asset })))
}

#[derive(Deserialize)]
pub struct ReturnRequest {
    location_id: Option<Uuid>,
    reason: Option<String>,
}

pub async fn return_asset(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
    Json(req): Json<ReturnRequest>,
) -> Result<Json<Value>, ApiError> {
    user.require_admin()?;
    let asset = load_asset_state(&state, id).await?;
    let location_id = match req.location_id {
        Some(location_id) => {
            ensure_location_active(&state, location_id).await?;
            location_id
        }
        None => asset.location_id,
    };
    let reason = normalize_optional(req.reason);

    let mut tx = state.pool.begin().await.map_err(ApiError::internal)?;
    sqlx::query(
        "UPDATE assets
         SET employee_id = NULL, department_id = NULL, location_id = $1,
             status = 'storage', updated_at = now()
         WHERE id = $2",
    )
    .bind(location_id)
    .bind(id)
    .execute(&mut *tx)
    .await
    .map_err(ApiError::internal)?;

    close_open_assignments(&mut tx, id)
        .await
        .map_err(ApiError::internal)?;

    insert_event(
        &mut tx,
        id,
        user.id,
        "returned",
        json!({
            "location_id": location_id,
            "reason": reason,
            "previous_employee_id": asset.employee_id,
            "previous_department_id": asset.department_id,
            "previous_location_id": asset.location_id,
        }),
    )
    .await
    .map_err(ApiError::internal)?;

    tx.commit().await.map_err(ApiError::internal)?;
    let asset = fetch_asset(&state, id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    Ok(Json(json!({ "data": asset })))
}

#[derive(Deserialize)]
pub struct RepairRequest {
    reason: Option<String>,
}

pub async fn repair(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
    Json(req): Json<RepairRequest>,
) -> Result<Json<Value>, ApiError> {
    user.require_admin()?;
    let asset = load_asset_state(&state, id).await?;
    let repair_location: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM locations WHERE type = 'repair' AND is_active = true ORDER BY name LIMIT 1",
    )
    .fetch_optional(&state.pool)
    .await
    .map_err(ApiError::internal)?;
    let Some(repair_location) = repair_location else {
        return Err(ApiError::bad_request(
            "NO_REPAIR_LOCATION",
            "No active location of type repair",
        ));
    };
    let reason = normalize_optional(req.reason);

    let mut tx = state.pool.begin().await.map_err(ApiError::internal)?;
    sqlx::query(
        "UPDATE assets
         SET status = 'repair', employee_id = NULL, department_id = NULL,
             location_id = $1, updated_at = now()
         WHERE id = $2",
    )
    .bind(repair_location)
    .bind(id)
    .execute(&mut *tx)
    .await
    .map_err(ApiError::internal)?;

    close_open_assignments(&mut tx, id)
        .await
        .map_err(ApiError::internal)?;

    insert_event(
        &mut tx,
        id,
        user.id,
        "sent_to_repair",
        json!({
            "repair_location_id": repair_location,
            "previous_location_id": asset.location_id,
            "previous_status": asset.status,
            "reason": reason.clone(),
        }),
    )
    .await
    .map_err(ApiError::internal)?;

    tx.commit().await.map_err(ApiError::internal)?;
    let pool = state.pool.clone();
    tokio::spawn(async move {
        crate::infra::notify::dispatch_event(
            &pool,
            "asset.sent_to_repair",
            json!({ "asset_id": id, "reason": reason }),
        )
        .await;
    });
    let asset = fetch_asset(&state, id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    Ok(Json(json!({ "data": asset })))
}

#[derive(Deserialize)]
pub struct RepairReturnRequest {
    location_id: Option<Uuid>,
    reason: Option<String>,
}

pub async fn repair_return(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
    Json(req): Json<RepairReturnRequest>,
) -> Result<Json<Value>, ApiError> {
    user.require_admin()?;
    let asset = load_asset_state(&state, id).await?;
    if asset.status != "repair" {
        return Err(ApiError::conflict(
            "ASSET_NOT_IN_REPAIR",
            "Asset is not in repair",
        ));
    }
    let location_id = match req.location_id {
        Some(location_id) => {
            ensure_location_active(&state, location_id).await?;
            location_id
        }
        None => {
            let previous: Option<String> = sqlx::query_scalar(
                "SELECT payload->>'previous_location_id' FROM events
                 WHERE entity_type = 'asset' AND entity_id = $1 AND event_type = 'sent_to_repair'
                 ORDER BY created_at DESC LIMIT 1",
            )
            .bind(id)
            .fetch_optional(&state.pool)
            .await
            .map_err(ApiError::internal)?;
            let previous_id = previous.and_then(|value| Uuid::parse_str(&value).ok());
            let valid_previous = match previous_id {
                Some(previous_id) => {
                    let exists: bool = sqlx::query_scalar(
                        "SELECT EXISTS(SELECT 1 FROM locations WHERE id = $1 AND is_active = true)",
                    )
                    .bind(previous_id)
                    .fetch_one(&state.pool)
                    .await
                    .map_err(ApiError::internal)?;
                    exists.then_some(previous_id)
                }
                None => None,
            };
            match valid_previous {
                Some(location_id) => location_id,
                None => {
                    let warehouse: Option<Uuid> = sqlx::query_scalar(
                        "SELECT id FROM locations WHERE type = 'warehouse' AND is_active = true ORDER BY name LIMIT 1",
                    )
                    .fetch_optional(&state.pool)
                    .await
                    .map_err(ApiError::internal)?;
                    warehouse.unwrap_or(asset.location_id)
                }
            }
        }
    };
    let reason = normalize_optional(req.reason);

    let mut tx = state.pool.begin().await.map_err(ApiError::internal)?;
    sqlx::query(
        "UPDATE assets
         SET status = 'storage', employee_id = NULL, department_id = NULL,
             location_id = $1, updated_at = now()
         WHERE id = $2",
    )
    .bind(location_id)
    .bind(id)
    .execute(&mut *tx)
    .await
    .map_err(ApiError::internal)?;

    close_open_assignments(&mut tx, id)
        .await
        .map_err(ApiError::internal)?;

    insert_event(
        &mut tx,
        id,
        user.id,
        "returned_from_repair",
        json!({
            "location_id": location_id,
            "previous_location_id": asset.location_id,
            "reason": reason,
        }),
    )
    .await
    .map_err(ApiError::internal)?;

    tx.commit().await.map_err(ApiError::internal)?;
    let asset = fetch_asset(&state, id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    Ok(Json(json!({ "data": asset })))
}

#[derive(Deserialize)]
pub struct WriteOffRequest {
    reason: Option<String>,
}

pub async fn write_off(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
    Json(req): Json<WriteOffRequest>,
) -> Result<Json<Value>, ApiError> {
    user.require_admin()?;
    let asset = load_asset_state(&state, id).await?;
    let reason = normalize_optional(req.reason);

    let mut tx = state.pool.begin().await.map_err(ApiError::internal)?;
    sqlx::query(
        "UPDATE assets
         SET status = 'written_off', employee_id = NULL, department_id = NULL,
             updated_at = now()
         WHERE id = $1",
    )
    .bind(id)
    .execute(&mut *tx)
    .await
    .map_err(ApiError::internal)?;

    close_open_assignments(&mut tx, id)
        .await
        .map_err(ApiError::internal)?;

    insert_event(
        &mut tx,
        id,
        user.id,
        "written_off",
        json!({
            "reason": reason.clone(),
            "previous_status": asset.status,
            "previous_employee_id": asset.employee_id,
            "previous_department_id": asset.department_id,
            "previous_location_id": asset.location_id,
        }),
    )
    .await
    .map_err(ApiError::internal)?;

    tx.commit().await.map_err(ApiError::internal)?;
    let pool = state.pool.clone();
    tokio::spawn(async move {
        crate::infra::notify::dispatch_event(
            &pool,
            "asset.written_off",
            json!({ "asset_id": id, "reason": reason }),
        )
        .await;
    });
    let asset = fetch_asset(&state, id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    Ok(Json(json!({ "data": asset })))
}

#[derive(Deserialize)]
pub struct MoveRequest {
    location_id: Uuid,
    reason: Option<String>,
}

pub async fn move_asset(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
    Json(req): Json<MoveRequest>,
) -> Result<Json<Value>, ApiError> {
    user.require_admin()?;
    let asset = load_asset_state(&state, id).await?;
    ensure_location_active(&state, req.location_id).await?;
    let reason = normalize_optional(req.reason);

    let mut tx = state.pool.begin().await.map_err(ApiError::internal)?;
    sqlx::query("UPDATE assets SET location_id = $1, updated_at = now() WHERE id = $2")
        .bind(req.location_id)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(ApiError::internal)?;

    sqlx::query(
        "UPDATE assignments SET location_id = $1
         WHERE asset_id = $2 AND returned_at IS NULL",
    )
    .bind(req.location_id)
    .bind(id)
    .execute(&mut *tx)
    .await
    .map_err(ApiError::internal)?;

    insert_event(
        &mut tx,
        id,
        user.id,
        "moved",
        json!({
            "from_location_id": asset.location_id,
            "to_location_id": req.location_id,
            "reason": reason,
        }),
    )
    .await
    .map_err(ApiError::internal)?;

    tx.commit().await.map_err(ApiError::internal)?;
    let pool = state.pool.clone();
    let from_location = asset.location_id;
    let to_location = req.location_id;
    tokio::spawn(async move {
        crate::infra::notify::dispatch_event(
            &pool,
            "asset.moved",
            json!({
                "asset_id": id,
                "from_location_id": from_location,
                "to_location_id": to_location,
            }),
        )
        .await;
    });
    let asset = fetch_asset(&state, id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    Ok(Json(json!({ "data": asset })))
}

pub async fn history(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
) -> Result<Json<Value>, ApiError> {
    ensure_asset_visible(&state, &user, id).await?;
    let exists: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM assets WHERE id = $1)")
        .bind(id)
        .fetch_one(&state.pool)
        .await
        .map_err(ApiError::internal)?;
    if !exists {
        return Err(ApiError::not_found());
    }

    let event_rows = sqlx::query(
        "SELECT e.id, e.event_type, e.actor_id, COALESCE(u.full_name, u.email) AS actor_name,
                e.payload, e.created_at
         FROM events e
         LEFT JOIN users u ON u.id = e.actor_id
         WHERE e.entity_type = 'asset' AND e.entity_id = $1
         ORDER BY e.created_at DESC, e.id DESC",
    )
    .bind(id)
    .fetch_all(&state.pool)
    .await
    .map_err(ApiError::internal)?;

    let mut events = Vec::with_capacity(event_rows.len());
    for row in &event_rows {
        events.push(json!({
            "id": row.try_get::<Uuid, _>("id").map_err(ApiError::internal)?,
            "event_type": row.try_get::<String, _>("event_type").map_err(ApiError::internal)?,
            "actor_id": row.try_get::<Option<Uuid>, _>("actor_id").map_err(ApiError::internal)?,
            "actor_name": row.try_get::<Option<String>, _>("actor_name").map_err(ApiError::internal)?,
            "payload": row.try_get::<Value, _>("payload").map_err(ApiError::internal)?,
            "created_at": row.try_get::<DateTime<Utc>, _>("created_at").map_err(ApiError::internal)?,
        }));
    }

    let assignment_rows = sqlx::query(
        "SELECT a.id, a.asset_id, a.employee_id, e.full_name AS employee_name,
                a.department_id, d.name AS department_name,
                a.location_id, l.name AS location_name,
                a.assigned_at, a.returned_at, a.reason
         FROM assignments a
         LEFT JOIN employees e ON e.id = a.employee_id
         LEFT JOIN locations d ON d.id = a.department_id
         LEFT JOIN locations l ON l.id = a.location_id
         WHERE a.asset_id = $1
         ORDER BY a.assigned_at DESC",
    )
    .bind(id)
    .fetch_all(&state.pool)
    .await
    .map_err(ApiError::internal)?;

    let mut assignments = Vec::with_capacity(assignment_rows.len());
    for row in &assignment_rows {
        assignments.push(json!({
            "id": row.try_get::<Uuid, _>("id").map_err(ApiError::internal)?,
            "asset_id": row.try_get::<Uuid, _>("asset_id").map_err(ApiError::internal)?,
            "employee_id": row.try_get::<Option<Uuid>, _>("employee_id").map_err(ApiError::internal)?,
            "employee_name": row.try_get::<Option<String>, _>("employee_name").map_err(ApiError::internal)?,
            "department_id": row.try_get::<Option<Uuid>, _>("department_id").map_err(ApiError::internal)?,
            "department_name": row.try_get::<Option<String>, _>("department_name").map_err(ApiError::internal)?,
            "location_id": row.try_get::<Option<Uuid>, _>("location_id").map_err(ApiError::internal)?,
            "location_name": row.try_get::<Option<String>, _>("location_name").map_err(ApiError::internal)?,
            "assigned_at": row.try_get::<DateTime<Utc>, _>("assigned_at").map_err(ApiError::internal)?,
            "returned_at": row.try_get::<Option<DateTime<Utc>>, _>("returned_at").map_err(ApiError::internal)?,
            "reason": row.try_get::<Option<String>, _>("reason").map_err(ApiError::internal)?,
        }));
    }

    Ok(Json(json!({
        "data": { "events": events, "assignments": assignments }
    })))
}
