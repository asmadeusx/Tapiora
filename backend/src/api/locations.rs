use std::collections::HashMap;

use axum::{
    Json,
    extract::{Path, Query, State},
};
use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::{Row, postgres::PgRow};
use uuid::Uuid;

use super::{ApiError, AppState, auth::CurrentUser};

const LOCATION_TYPES: [&str; 10] = [
    "holding",
    "legal_entity",
    "office",
    "room",
    "department",
    "workplace",
    "warehouse",
    "rack",
    "common",
    "repair",
];

pub(super) fn validate_location_type(kind: &str) -> Result<(), ApiError> {
    if LOCATION_TYPES.contains(&kind) {
        Ok(())
    } else {
        Err(ApiError::bad_request(
            "INVALID_LOCATION_TYPE",
            format!("Unknown location type: {kind}"),
        ))
    }
}

fn normalize_optional(value: Option<String>) -> Option<String> {
    value
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn location_json(row: &PgRow) -> Result<Value, sqlx::Error> {
    Ok(json!({
        "id": row.try_get::<Uuid, _>("id")?,
        "parent_id": row.try_get::<Option<Uuid>, _>("parent_id")?,
        "type": row.try_get::<String, _>("type")?,
        "name": row.try_get::<String, _>("name")?,
        "code": row.try_get::<Option<String>, _>("code")?,
        "attrs": row.try_get::<Value, _>("attrs")?,
        "notes": row.try_get::<Option<String>, _>("notes")?,
        "is_active": row.try_get::<bool, _>("is_active")?,
        "created_at": row.try_get::<DateTime<Utc>, _>("created_at")?,
        "updated_at": row.try_get::<DateTime<Utc>, _>("updated_at")?,
    }))
}

const LOCATION_SELECT: &str = "SELECT id, parent_id, type, name, code, attrs, notes, is_active, created_at, updated_at FROM locations";

async fn fetch_location(state: &AppState, id: Uuid) -> Result<Option<Value>, ApiError> {
    let sql = format!("{LOCATION_SELECT} WHERE id = $1");
    let row = sqlx::query(&sql)
        .bind(id)
        .fetch_optional(&state.pool)
        .await
        .map_err(ApiError::internal)?;
    match row {
        Some(row) => Ok(Some(location_json(&row).map_err(ApiError::internal)?)),
        None => Ok(None),
    }
}

#[derive(Deserialize)]
pub struct ListLocationsQuery {
    page: Option<i64>,
    per_page: Option<i64>,
    #[serde(rename = "type")]
    location_type: Option<String>,
    is_active: Option<bool>,
}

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

    let total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM locations
         WHERE ($1::text IS NULL OR type = $1)
           AND ($2::bool IS NULL OR is_active = $2)",
    )
    .bind(location_type)
    .bind(params.is_active)
    .fetch_one(&state.pool)
    .await
    .map_err(ApiError::internal)?;

    let offset = (page - 1) * per_page;
    let sql = format!(
        "{LOCATION_SELECT}
         WHERE ($1::text IS NULL OR type = $1)
           AND ($2::bool IS NULL OR is_active = $2)
         ORDER BY name ASC
         LIMIT $3 OFFSET $4"
    );
    let rows = sqlx::query(&sql)
        .bind(location_type)
        .bind(params.is_active)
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

fn build_tree_node(
    id: Uuid,
    nodes: &HashMap<Uuid, Value>,
    children: &HashMap<Uuid, Vec<Uuid>>,
) -> Value {
    let mut node = nodes.get(&id).cloned().unwrap_or(Value::Null);
    let child_values = children
        .get(&id)
        .map(|ids| {
            ids.iter()
                .map(|child_id| build_tree_node(*child_id, nodes, children))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    if let Some(object) = node.as_object_mut() {
        object.insert("children".to_string(), Value::Array(child_values));
    }
    node
}

pub async fn locations_tree(
    State(state): State<AppState>,
    _user: CurrentUser,
) -> Result<Json<Value>, ApiError> {
    let sql = format!("{LOCATION_SELECT} ORDER BY lower(name) ASC, created_at ASC");
    let rows = sqlx::query(&sql)
        .fetch_all(&state.pool)
        .await
        .map_err(ApiError::internal)?;

    let mut nodes: HashMap<Uuid, Value> = HashMap::new();
    let mut parent_ids: HashMap<Uuid, Option<Uuid>> = HashMap::new();
    let mut children: HashMap<Uuid, Vec<Uuid>> = HashMap::new();

    for row in &rows {
        let id: Uuid = row.try_get("id").map_err(ApiError::internal)?;
        let parent_id: Option<Uuid> = row.try_get("parent_id").map_err(ApiError::internal)?;
        nodes.insert(id, location_json(row).map_err(ApiError::internal)?);
        parent_ids.insert(id, parent_id);
    }

    for (id, parent_id) in &parent_ids {
        if let Some(parent_id) = parent_id
            && nodes.contains_key(parent_id)
        {
            children.entry(*parent_id).or_default().push(*id);
        }
    }

    let roots: Vec<Uuid> = parent_ids
        .iter()
        .filter(|(_, parent_id)| match parent_id {
            None => true,
            Some(parent) => !nodes.contains_key(parent),
        })
        .map(|(id, _)| *id)
        .collect();
    let mut root_ids = roots;
    root_ids.sort_by_key(|id| {
        nodes
            .get(id)
            .and_then(|node| node.get("name"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_lowercase()
    });

    let tree = root_ids
        .into_iter()
        .map(|id| build_tree_node(id, &nodes, &children))
        .collect::<Vec<_>>();

    Ok(Json(json!({ "data": tree })))
}

pub async fn get_location(
    State(state): State<AppState>,
    _user: CurrentUser,
    Path(id): Path<Uuid>,
) -> Result<Json<Value>, ApiError> {
    let location = fetch_location(&state, id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    Ok(Json(json!({ "data": location })))
}

#[derive(Deserialize)]
pub struct CreateLocationRequest {
    parent_id: Option<Uuid>,
    #[serde(rename = "type")]
    location_type: String,
    name: String,
    code: Option<String>,
    attrs: Option<Value>,
    notes: Option<String>,
}

async fn validate_parent(state: &AppState, parent_id: Option<Uuid>) -> Result<(), ApiError> {
    if let Some(parent_id) = parent_id {
        let row = sqlx::query("SELECT is_active FROM locations WHERE id = $1")
            .bind(parent_id)
            .fetch_optional(&state.pool)
            .await
            .map_err(ApiError::internal)?;
        let Some(row) = row else {
            return Err(ApiError::validation("Parent location not found"));
        };
        let is_active: bool = row.try_get("is_active").map_err(ApiError::internal)?;
        if !is_active {
            return Err(ApiError::validation("Parent location is inactive"));
        }
    }
    Ok(())
}

async fn validate_no_cycle(
    state: &AppState,
    location_id: Uuid,
    new_parent_id: Option<Uuid>,
) -> Result<(), ApiError> {
    let Some(new_parent_id) = new_parent_id else {
        return Ok(());
    };
    if new_parent_id == location_id {
        return Err(ApiError::bad_request(
            "LOCATION_CYCLE",
            "A location cannot be its own parent",
        ));
    }
    let is_descendant: bool = sqlx::query_scalar(
        "WITH RECURSIVE ancestors AS (
            SELECT id, parent_id FROM locations WHERE id = $1
            UNION ALL
            SELECT l.id, l.parent_id
            FROM locations l
            JOIN ancestors a ON l.id = a.parent_id
         )
         SELECT EXISTS(SELECT 1 FROM ancestors WHERE id = $2)",
    )
    .bind(new_parent_id)
    .bind(location_id)
    .fetch_one(&state.pool)
    .await
    .map_err(ApiError::internal)?;
    if is_descendant {
        return Err(ApiError::bad_request(
            "LOCATION_CYCLE",
            "Cannot move a location into itself or its descendants",
        ));
    }
    Ok(())
}

pub(super) async fn validate_legal_entity_rule(
    state: &AppState,
    location_id: Option<Uuid>,
    parent_id: Option<Uuid>,
    location_type: &str,
) -> Result<(), ApiError> {
    if location_type != "legal_entity" {
        return Ok(());
    }
    match parent_id {
        None => {
            let count: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM locations
                 WHERE type = 'legal_entity' AND parent_id IS NULL
                   AND ($1::uuid IS NULL OR id <> $1)",
            )
            .bind(location_id)
            .fetch_one(&state.pool)
            .await
            .map_err(ApiError::internal)?;
            if count > 0 {
                return Err(ApiError::bad_request(
                    "MULTI_ORG_REQUIRES_HOLDING",
                    "A second legal entity requires a holding parent",
                ));
            }
        }
        Some(parent_id) => {
            let parent_type: Option<String> =
                sqlx::query_scalar("SELECT type FROM locations WHERE id = $1")
                    .bind(parent_id)
                    .fetch_optional(&state.pool)
                    .await
                    .map_err(ApiError::internal)?;
            if parent_type.as_deref() != Some("holding") {
                return Err(ApiError::validation(
                    "Legal entity must be placed under a holding",
                ));
            }
        }
    }
    Ok(())
}

async fn check_location_in_use(state: &AppState, id: Uuid) -> Result<(), ApiError> {
    let children = sqlx::query_scalar::<_, String>(
        "SELECT name FROM locations WHERE parent_id = $1 ORDER BY name LIMIT 20",
    )
    .bind(id)
    .fetch_all(&state.pool)
    .await
    .map_err(ApiError::internal)?;

    let assets = sqlx::query_scalar::<_, String>(
        "SELECT short_code FROM assets WHERE location_id = $1 ORDER BY short_code LIMIT 20",
    )
    .bind(id)
    .fetch_all(&state.pool)
    .await
    .map_err(ApiError::internal)?;

    if !children.is_empty() {
        let mut message = format!("Location has children: {}", children.join(", "));
        if !assets.is_empty() {
            message.push_str(&format!("; assets: {}", assets.join(", ")));
        }
        return Err(ApiError::conflict("LOCATION_HAS_CHILDREN", message));
    }
    if !assets.is_empty() {
        return Err(ApiError::conflict(
            "LOCATION_HAS_ASSETS",
            format!("Location has assets: {}", assets.join(", ")),
        ));
    }
    Ok(())
}

pub async fn create_location(
    State(state): State<AppState>,
    user: CurrentUser,
    Json(req): Json<CreateLocationRequest>,
) -> Result<Json<Value>, ApiError> {
    user.require_admin()?;

    validate_location_type(&req.location_type)?;
    let name = req.name.trim().to_string();
    if name.is_empty() {
        return Err(ApiError::validation("Location name is required"));
    }
    let code = normalize_optional(req.code);
    let notes = normalize_optional(req.notes);
    let attrs = req.attrs.unwrap_or_else(|| json!({}));
    if !attrs.is_object() {
        return Err(ApiError::validation("attrs must be a JSON object"));
    }

    validate_parent(&state, req.parent_id).await?;
    validate_legal_entity_rule(&state, None, req.parent_id, &req.location_type).await?;

    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO locations (id, parent_id, type, name, code, attrs, notes)
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(id)
    .bind(req.parent_id)
    .bind(&req.location_type)
    .bind(&name)
    .bind(&code)
    .bind(&attrs)
    .bind(&notes)
    .execute(&state.pool)
    .await
    .map_err(ApiError::internal)?;

    let location = fetch_location(&state, id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    Ok(Json(json!({ "data": location })))
}

#[derive(Deserialize)]
pub struct MoveLocationRequest {
    parent_id: Option<Uuid>,
}

fn deserialize_optional_option<'de, D, T>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::de::DeserializeOwned,
{
    Option::<T>::deserialize(deserializer).map(Some)
}

#[derive(Deserialize)]
pub struct PatchLocationRequest {
    #[serde(default, deserialize_with = "deserialize_optional_option")]
    parent_id: Option<Option<Uuid>>,
    #[serde(rename = "type")]
    location_type: Option<String>,
    name: Option<String>,
    code: Option<String>,
    attrs: Option<Value>,
    notes: Option<String>,
    is_active: Option<bool>,
}

pub async fn update_location(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
    Json(req): Json<PatchLocationRequest>,
) -> Result<Json<Value>, ApiError> {
    user.require_admin()?;

    let row = sqlx::query(
        "SELECT parent_id, type, name, code, attrs, notes, is_active FROM locations WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(&state.pool)
    .await
    .map_err(ApiError::internal)?
    .ok_or_else(ApiError::not_found)?;

    let current_parent: Option<Uuid> = row.try_get("parent_id").map_err(ApiError::internal)?;
    let current_type: String = row.try_get("type").map_err(ApiError::internal)?;
    let current_name: String = row.try_get("name").map_err(ApiError::internal)?;
    let current_code: Option<String> = row.try_get("code").map_err(ApiError::internal)?;
    let current_attrs: Value = row.try_get("attrs").map_err(ApiError::internal)?;
    let current_notes: Option<String> = row.try_get("notes").map_err(ApiError::internal)?;
    let current_active: bool = row.try_get("is_active").map_err(ApiError::internal)?;

    let parent_id = match req.parent_id {
        Some(value) => value,
        None => current_parent,
    };
    let location_type = req.location_type.unwrap_or_else(|| current_type.clone());
    validate_location_type(&location_type)?;
    let name = match req.name {
        Some(value) => {
            let trimmed = value.trim().to_string();
            if trimmed.is_empty() {
                return Err(ApiError::validation("Location name is required"));
            }
            trimmed
        }
        None => current_name,
    };
    let code = match req.code {
        Some(value) => normalize_optional(Some(value)),
        None => current_code,
    };
    let attrs = match req.attrs {
        Some(value) => value,
        None => current_attrs,
    };
    if !attrs.is_object() {
        return Err(ApiError::validation("attrs must be a JSON object"));
    }
    let notes = match req.notes {
        Some(value) => normalize_optional(Some(value)),
        None => current_notes,
    };
    let is_active = req.is_active.unwrap_or(current_active);

    if parent_id != current_parent {
        validate_parent(&state, parent_id).await?;
        validate_no_cycle(&state, id, parent_id).await?;
    }
    if location_type != current_type || parent_id != current_parent {
        validate_legal_entity_rule(&state, Some(id), parent_id, &location_type).await?;
    }
    if current_active && !is_active {
        check_location_in_use(&state, id).await?;
    }

    sqlx::query(
        "UPDATE locations
         SET parent_id = $1, type = $2, name = $3, code = $4, attrs = $5,
             notes = $6, is_active = $7, updated_at = now()
         WHERE id = $8",
    )
    .bind(parent_id)
    .bind(&location_type)
    .bind(&name)
    .bind(&code)
    .bind(&attrs)
    .bind(&notes)
    .bind(is_active)
    .bind(id)
    .execute(&state.pool)
    .await
    .map_err(ApiError::internal)?;

    let location = fetch_location(&state, id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    Ok(Json(json!({ "data": location })))
}

pub async fn move_location(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
    Json(req): Json<MoveLocationRequest>,
) -> Result<Json<Value>, ApiError> {
    user.require_admin()?;

    let row = sqlx::query("SELECT parent_id, type FROM locations WHERE id = $1")
        .bind(id)
        .fetch_optional(&state.pool)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(ApiError::not_found)?;
    let current_parent: Option<Uuid> = row.try_get("parent_id").map_err(ApiError::internal)?;
    let location_type: String = row.try_get("type").map_err(ApiError::internal)?;

    if req.parent_id != current_parent {
        validate_parent(&state, req.parent_id).await?;
        validate_no_cycle(&state, id, req.parent_id).await?;
        validate_legal_entity_rule(&state, Some(id), req.parent_id, &location_type).await?;
    }

    sqlx::query("UPDATE locations SET parent_id = $1, updated_at = now() WHERE id = $2")
        .bind(req.parent_id)
        .bind(id)
        .execute(&state.pool)
        .await
        .map_err(ApiError::internal)?;

    let location = fetch_location(&state, id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    Ok(Json(json!({ "data": location })))
}

/// Soft delete: deactivates a location if it has no children and no assets.
pub async fn deactivate_location(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
) -> Result<Json<Value>, ApiError> {
    user.require_admin()?;

    let exists: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM locations WHERE id = $1)")
        .bind(id)
        .fetch_one(&state.pool)
        .await
        .map_err(ApiError::internal)?;
    if !exists {
        return Err(ApiError::not_found());
    }

    check_location_in_use(&state, id).await?;

    sqlx::query("UPDATE locations SET is_active = false, updated_at = now() WHERE id = $1")
        .bind(id)
        .execute(&state.pool)
        .await
        .map_err(ApiError::internal)?;

    let location = fetch_location(&state, id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    Ok(Json(json!({ "data": location })))
}
