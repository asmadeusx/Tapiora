use axum::{
    Json,
    extract::{Path, Query, State},
};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};
use sqlx::{Postgres, Row, Transaction, postgres::PgRow};
use uuid::Uuid;

use super::{ApiError, AppState, auth::CurrentUser, auth::is_unique_violation};

const ASSET_TYPES: [&str; 11] = [
    "laptop", "pc", "monitor", "ups", "printer", "mfp", "server", "switch", "phone", "tablet",
    "other",
];
const ASSET_STATUSES: [&str; 4] = ["in_use", "storage", "repair", "written_off"];

const ASSET_SELECT: &str = "SELECT a.id, a.short_code, a.inventory_number, a.serial_number, a.name,
        a.type, a.manufacturer, a.model, a.status,
        a.location_id, l.name AS location_name,
        a.employee_id, e.full_name AS employee_name,
        a.department_id, d.name AS department_name,
        a.attrs, a.purchase_date, a.warranty_until, a.cost::float8 AS cost,
        a.cost_currency, a.notes, a.created_at, a.updated_at
 FROM assets a
 JOIN locations l ON l.id = a.location_id
 LEFT JOIN employees e ON e.id = a.employee_id
 LEFT JOIN locations d ON d.id = a.department_id";

fn asset_json(row: &PgRow) -> Result<Value, sqlx::Error> {
    Ok(json!({
        "id": row.try_get::<Uuid, _>("id")?,
        "short_code": row.try_get::<String, _>("short_code")?,
        "inventory_number": row.try_get::<Option<String>, _>("inventory_number")?,
        "serial_number": row.try_get::<Option<String>, _>("serial_number")?,
        "name": row.try_get::<String, _>("name")?,
        "type": row.try_get::<String, _>("type")?,
        "manufacturer": row.try_get::<Option<String>, _>("manufacturer")?,
        "model": row.try_get::<Option<String>, _>("model")?,
        "status": row.try_get::<String, _>("status")?,
        "location_id": row.try_get::<Uuid, _>("location_id")?,
        "location_name": row.try_get::<String, _>("location_name")?,
        "employee_id": row.try_get::<Option<Uuid>, _>("employee_id")?,
        "employee_name": row.try_get::<Option<String>, _>("employee_name")?,
        "department_id": row.try_get::<Option<Uuid>, _>("department_id")?,
        "department_name": row.try_get::<Option<String>, _>("department_name")?,
        "attrs": row.try_get::<Value, _>("attrs")?,
        "purchase_date": row.try_get::<Option<NaiveDate>, _>("purchase_date")?,
        "warranty_until": row.try_get::<Option<NaiveDate>, _>("warranty_until")?,
        "cost": row.try_get::<Option<f64>, _>("cost")?,
        "cost_currency": row.try_get::<String, _>("cost_currency")?,
        "notes": row.try_get::<Option<String>, _>("notes")?,
        "created_at": row.try_get::<DateTime<Utc>, _>("created_at")?,
        "updated_at": row.try_get::<DateTime<Utc>, _>("updated_at")?,
    }))
}

pub(super) async fn fetch_asset(state: &AppState, id: Uuid) -> Result<Option<Value>, ApiError> {
    let sql = format!("{ASSET_SELECT} WHERE a.id = $1");
    let row = sqlx::query(&sql)
        .bind(id)
        .fetch_optional(&state.pool)
        .await
        .map_err(ApiError::internal)?;
    match row {
        Some(row) => Ok(Some(asset_json(&row).map_err(ApiError::internal)?)),
        None => Ok(None),
    }
}

#[derive(Deserialize)]
pub struct ListAssetsQuery {
    page: Option<i64>,
    per_page: Option<i64>,
    sort: Option<String>,
    order: Option<String>,
    q: Option<String>,
    #[serde(rename = "type")]
    asset_type: Option<String>,
    status: Option<String>,
    location_id: Option<Uuid>,
    employee_id: Option<Uuid>,
    department_id: Option<Uuid>,
    warranty_days: Option<i32>,
}

pub(super) async fn ensure_asset_visible(
    state: &AppState,
    user: &CurrentUser,
    asset_id: Uuid,
) -> Result<(), ApiError> {
    if user.role != "employee" {
        return Ok(());
    }
    let Some(employee_id) = user.employee_id else {
        return Err(ApiError::forbidden());
    };
    let row = sqlx::query(
        "SELECT a.employee_id, a.department_id, l.attrs->>'employee_id' AS location_employee_id
         FROM assets a
         JOIN locations l ON l.id = a.location_id
         WHERE a.id = $1",
    )
    .bind(asset_id)
    .fetch_optional(&state.pool)
    .await
    .map_err(ApiError::internal)?
    .ok_or_else(ApiError::not_found)?;

    let asset_employee: Option<Uuid> = row.try_get("employee_id").map_err(ApiError::internal)?;
    let asset_department: Option<Uuid> =
        row.try_get("department_id").map_err(ApiError::internal)?;
    let location_employee: Option<String> = row
        .try_get("location_employee_id")
        .map_err(ApiError::internal)?;

    let own = asset_employee == Some(employee_id);
    let department =
        user.employee_department_id.is_some() && asset_department == user.employee_department_id;
    let workplace = asset_employee.is_none()
        && asset_department.is_none()
        && location_employee.as_deref() == Some(employee_id.to_string().as_str());
    if own || department || workplace {
        Ok(())
    } else {
        Err(ApiError::forbidden())
    }
}

pub async fn list_assets(
    State(state): State<AppState>,
    user: CurrentUser,
    Query(params): Query<ListAssetsQuery>,
) -> Result<Json<Value>, ApiError> {
    let scope_employee = if user.role == "employee" {
        Some(user.employee_id.ok_or_else(ApiError::forbidden)?)
    } else {
        None
    };
    let scope_department = if user.role == "employee" {
        user.employee_department_id
    } else {
        None
    };

    let per_page = match params.per_page.unwrap_or(50) {
        25 | 50 | 100 => params.per_page.unwrap_or(50),
        _ => 50,
    };
    let page = params.page.unwrap_or(1).max(1);

    let sort_column = match params.sort.as_deref().unwrap_or("updated_at") {
        "short_code" => "a.short_code",
        "inventory_number" => "a.inventory_number",
        "name" => "a.name",
        "type" => "a.type",
        "status" => "a.status",
        "location" => "l.name",
        "employee" => "e.full_name",
        "department" => "d.name",
        "warranty_until" => "a.warranty_until",
        "created_at" => "a.created_at",
        "updated_at" => "a.updated_at",
        _ => "a.updated_at",
    };
    let direction = match params.order.as_deref().unwrap_or("desc") {
        "asc" => "ASC",
        "desc" => "DESC",
        _ => "DESC",
    };

    let pattern = params
        .q
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| format!("%{value}%"));

    let filter_sql = "WHERE ($1::text IS NULL
            OR a.short_code ILIKE $1
            OR COALESCE(a.inventory_number, '') ILIKE $1
            OR COALESCE(a.serial_number, '') ILIKE $1
            OR a.name ILIKE $1
            OR COALESCE(a.manufacturer, '') ILIKE $1
            OR COALESCE(a.model, '') ILIKE $1
            OR COALESCE(a.notes, '') ILIKE $1)
        AND ($2::text IS NULL OR a.type = $2)
        AND ($3::text IS NULL OR a.status = $3)
        AND ($4::uuid IS NULL OR a.location_id IN (
            WITH RECURSIVE descendants AS (
                SELECT id FROM locations WHERE id = $4
                UNION ALL
                SELECT l2.id FROM locations l2 JOIN descendants ds ON l2.parent_id = ds.id
            )
            SELECT id FROM descendants
        ))
        AND ($5::uuid IS NULL OR a.employee_id = $5)
        AND ($6::uuid IS NULL OR a.department_id = $6)
        AND ($7::int IS NULL OR (a.warranty_until IS NOT NULL
            AND a.warranty_until >= CURRENT_DATE
            AND a.warranty_until <= CURRENT_DATE + $7))
        AND ($8::uuid IS NULL
            OR a.employee_id = $8
            OR ($9::uuid IS NOT NULL AND a.department_id = $9)
            OR (a.employee_id IS NULL AND a.department_id IS NULL
                AND l.attrs->>'employee_id' = $8::text))";

    let count_sql = format!(
        "SELECT count(*)
         FROM assets a
         JOIN locations l ON l.id = a.location_id
         LEFT JOIN employees e ON e.id = a.employee_id
         LEFT JOIN locations d ON d.id = a.department_id
         {filter_sql}"
    );
    let total: i64 = sqlx::query_scalar(&count_sql)
        .bind(&pattern)
        .bind(params.asset_type.as_deref())
        .bind(params.status.as_deref())
        .bind(params.location_id)
        .bind(params.employee_id)
        .bind(params.department_id)
        .bind(params.warranty_days)
        .bind(scope_employee)
        .bind(scope_department)
        .fetch_one(&state.pool)
        .await
        .map_err(ApiError::internal)?;

    let offset = (page - 1) * per_page;
    let sql = format!(
        "{ASSET_SELECT}
         {filter_sql}
         ORDER BY {sort_column} {direction} NULLS LAST, a.id {direction}
         LIMIT $10 OFFSET $11"
    );
    let rows = sqlx::query(&sql)
        .bind(&pattern)
        .bind(params.asset_type.as_deref())
        .bind(params.status.as_deref())
        .bind(params.location_id)
        .bind(params.employee_id)
        .bind(params.department_id)
        .bind(params.warranty_days)
        .bind(scope_employee)
        .bind(scope_department)
        .bind(per_page)
        .bind(offset)
        .fetch_all(&state.pool)
        .await
        .map_err(ApiError::internal)?;

    let mut data = Vec::with_capacity(rows.len());
    for row in &rows {
        data.push(asset_json(row).map_err(ApiError::internal)?);
    }

    Ok(Json(json!({
        "data": data,
        "meta": { "page": page, "per_page": per_page, "total": total }
    })))
}

pub async fn get_asset(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
) -> Result<Json<Value>, ApiError> {
    ensure_asset_visible(&state, &user, id).await?;
    let asset = fetch_asset(&state, id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    Ok(Json(json!({ "data": asset })))
}

pub async fn get_asset_by_code(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(short_code): Path<String>,
) -> Result<Json<Value>, ApiError> {
    let asset_id: Option<Uuid> = sqlx::query_scalar("SELECT id FROM assets WHERE short_code = $1")
        .bind(&short_code)
        .fetch_optional(&state.pool)
        .await
        .map_err(ApiError::internal)?;
    let Some(asset_id) = asset_id else {
        return Err(ApiError::not_found());
    };
    ensure_asset_visible(&state, &user, asset_id).await?;
    let sql = format!("{ASSET_SELECT} WHERE a.short_code = $1");
    let row = sqlx::query(&sql)
        .bind(&short_code)
        .fetch_optional(&state.pool)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(ApiError::not_found)?;
    Ok(Json(
        json!({ "data": asset_json(&row).map_err(ApiError::internal)? }),
    ))
}

fn deserialize_optional_option<'de, D, T>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: DeserializeOwned,
{
    Option::<T>::deserialize(deserializer).map(Some)
}

pub(super) fn normalize_optional(value: Option<String>) -> Option<String> {
    value
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

pub(super) fn normalize_inventory(value: Option<String>) -> Option<String> {
    normalize_optional(value).map(|value| value.trim_start_matches('#').to_string())
}

pub(super) fn validate_asset_type(value: &str) -> Result<(), ApiError> {
    if ASSET_TYPES.contains(&value) {
        Ok(())
    } else {
        Err(ApiError::validation("Invalid asset type"))
    }
}

pub(super) fn validate_asset_status(value: &str) -> Result<(), ApiError> {
    if ASSET_STATUSES.contains(&value) {
        Ok(())
    } else {
        Err(ApiError::validation("Invalid asset status"))
    }
}

pub(super) fn parse_date(
    value: Option<String>,
    field: &str,
) -> Result<Option<NaiveDate>, ApiError> {
    let Some(value) = normalize_optional(value) else {
        return Ok(None);
    };
    NaiveDate::parse_from_str(&value, "%Y-%m-%d")
        .map(Some)
        .map_err(|_| ApiError::validation(format!("{field}: invalid date, expected YYYY-MM-DD")))
}

pub(super) fn parse_cost(value: Option<f64>) -> Result<Option<String>, ApiError> {
    match value {
        None => Ok(None),
        Some(cost) => {
            if !cost.is_finite() || cost < 0.0 {
                return Err(ApiError::validation("Cost must be a non-negative number"));
            }
            Ok(Some(format!("{cost:.2}")))
        }
    }
}

fn parse_cost_text(value: Option<f64>) -> Result<Option<String>, ApiError> {
    parse_cost(value)
}

async fn validate_location_exists(state: &AppState, location_id: Uuid) -> Result<(), ApiError> {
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
    Ok(())
}

async fn validate_asset_responsible(
    state: &AppState,
    employee_id: Option<Uuid>,
    department_id: Option<Uuid>,
) -> Result<(), ApiError> {
    if employee_id.is_some() && department_id.is_some() {
        return Err(ApiError::validation(
            "Asset can be assigned to either an employee or a department, not both",
        ));
    }
    if let Some(employee_id) = employee_id {
        let exists: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM employees WHERE id = $1 AND is_active = true)",
        )
        .bind(employee_id)
        .fetch_one(&state.pool)
        .await
        .map_err(ApiError::internal)?;
        if !exists {
            return Err(ApiError::validation("Employee not found or inactive"));
        }
    }
    if let Some(department_id) = department_id {
        let exists: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM locations WHERE id = $1 AND type = 'department' AND is_active = true)",
        )
        .bind(department_id)
        .fetch_one(&state.pool)
        .await
        .map_err(ApiError::internal)?;
        if !exists {
            return Err(ApiError::validation(
                "Department must be an active location of type department",
            ));
        }
    }
    Ok(())
}

async fn next_sequence(tx: &mut Transaction<'_, Postgres>, key: &str) -> Result<i64, sqlx::Error> {
    let value: Option<Value> =
        sqlx::query_scalar("SELECT value FROM settings WHERE key = $1 FOR UPDATE")
            .bind(key)
            .fetch_optional(&mut **tx)
            .await?;
    let current = value.and_then(|value| value.as_i64()).unwrap_or(1).max(1);
    let next = current + 1;
    sqlx::query(
        "INSERT INTO settings (key, value) VALUES ($1, to_jsonb($2::bigint))
         ON CONFLICT (key) DO UPDATE SET value = EXCLUDED.value",
    )
    .bind(key)
    .bind(next)
    .execute(&mut **tx)
    .await?;
    Ok(current)
}

pub(super) async fn generate_short_code(
    tx: &mut Transaction<'_, Postgres>,
) -> Result<String, sqlx::Error> {
    loop {
        let seq = next_sequence(tx, "short_code_next_seq").await?;
        let candidate = format!("A-{seq:06}");
        let exists: bool =
            sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM assets WHERE short_code = $1)")
                .bind(&candidate)
                .fetch_one(&mut **tx)
                .await?;
        if !exists {
            return Ok(candidate);
        }
    }
}

async fn org_code_for_location(
    tx: &mut Transaction<'_, Postgres>,
    location_id: Uuid,
) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar(
        "WITH RECURSIVE ancestors AS (
            SELECT id, parent_id, type, code, 0 AS depth FROM locations WHERE id = $1
            UNION ALL
            SELECT l.id, l.parent_id, l.type, l.code, a.depth + 1
            FROM locations l JOIN ancestors a ON l.id = a.parent_id
         )
         SELECT code FROM ancestors
         WHERE type = 'legal_entity' AND code IS NOT NULL AND code <> ''
         ORDER BY depth ASC
         LIMIT 1",
    )
    .bind(location_id)
    .fetch_optional(&mut **tx)
    .await
}

async fn setting_value(
    tx: &mut Transaction<'_, Postgres>,
    key: &str,
) -> Result<Option<Value>, sqlx::Error> {
    sqlx::query_scalar("SELECT value FROM settings WHERE key = $1")
        .bind(key)
        .fetch_optional(&mut **tx)
        .await
}

pub(super) async fn generate_inventory_number(
    tx: &mut Transaction<'_, Postgres>,
    location_id: Uuid,
) -> Result<String, ApiError> {
    let format = setting_value(tx, "inventory_format")
        .await
        .map_err(ApiError::internal)?
        .and_then(|value| value.as_str().map(ToString::to_string))
        .unwrap_or_else(|| "with_org_code".to_string());
    let length = setting_value(tx, "inventory_number_length")
        .await
        .map_err(ApiError::internal)?
        .and_then(|value| value.as_i64())
        .and_then(|value| usize::try_from(value).ok())
        .filter(|value| *value >= 6)
        .unwrap_or(6);

    let prefix = if format == "without_org_code" {
        String::new()
    } else {
        org_code_for_location(tx, location_id)
            .await
            .map_err(ApiError::internal)?
            .unwrap_or_default()
    };

    loop {
        let seq = next_sequence(tx, "inventory_next_seq")
            .await
            .map_err(ApiError::internal)?;
        let candidate = format!("{prefix}{seq:0length$}");
        let exists: bool =
            sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM assets WHERE inventory_number = $1)")
                .bind(&candidate)
                .fetch_one(&mut **tx)
                .await
                .map_err(ApiError::internal)?;
        if !exists {
            return Ok(candidate);
        }
    }
}

#[derive(Deserialize)]
pub struct CreateAssetRequest {
    name: String,
    #[serde(rename = "type")]
    asset_type: String,
    status: String,
    location_id: Uuid,
    inventory_number: Option<String>,
    serial_number: Option<String>,
    manufacturer: Option<String>,
    model: Option<String>,
    employee_id: Option<Uuid>,
    department_id: Option<Uuid>,
    attrs: Option<Value>,
    purchase_date: Option<String>,
    warranty_until: Option<String>,
    cost: Option<f64>,
    cost_currency: Option<String>,
    notes: Option<String>,
}

pub async fn create_asset(
    State(state): State<AppState>,
    user: CurrentUser,
    Json(req): Json<CreateAssetRequest>,
) -> Result<Json<Value>, ApiError> {
    user.require_admin()?;

    let name = req.name.trim().to_string();
    if name.is_empty() {
        return Err(ApiError::validation("Asset name is required"));
    }
    validate_asset_type(&req.asset_type)?;
    validate_asset_status(&req.status)?;
    validate_location_exists(&state, req.location_id).await?;
    validate_asset_responsible(&state, req.employee_id, req.department_id).await?;

    let attrs = req.attrs.unwrap_or_else(|| json!({}));
    if !attrs.is_object() {
        return Err(ApiError::validation("attrs must be a JSON object"));
    }
    let purchase_date = parse_date(req.purchase_date, "purchase_date")?;
    let warranty_until = parse_date(req.warranty_until, "warranty_until")?;
    let cost = parse_cost(req.cost)?;
    let cost_currency = req
        .cost_currency
        .map(|value| value.trim().to_uppercase())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "RUB".to_string());
    if cost_currency.chars().count() != 3 {
        return Err(ApiError::validation(
            "cost_currency must be a 3-letter ISO code",
        ));
    }

    let mut tx = state.pool.begin().await.map_err(ApiError::internal)?;

    let short_code = generate_short_code(&mut tx)
        .await
        .map_err(ApiError::internal)?;

    let inventory_number = match normalize_inventory(req.inventory_number) {
        Some(value) => Some(value),
        None => Some(generate_inventory_number(&mut tx, req.location_id).await?),
    };

    let id = Uuid::now_v7();
    let result = sqlx::query(
        "INSERT INTO assets (
            id, short_code, inventory_number, serial_number, name, type,
            manufacturer, model, status, location_id, employee_id, department_id,
            attrs, purchase_date, warranty_until, cost, cost_currency, notes
         )
         VALUES (
            $1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12,
            $13, $14, $15, $16::numeric(14, 2), $17, $18
         )",
    )
    .bind(id)
    .bind(&short_code)
    .bind(&inventory_number)
    .bind(normalize_optional(req.serial_number))
    .bind(&name)
    .bind(&req.asset_type)
    .bind(normalize_optional(req.manufacturer))
    .bind(normalize_optional(req.model))
    .bind(&req.status)
    .bind(req.location_id)
    .bind(req.employee_id)
    .bind(req.department_id)
    .bind(&attrs)
    .bind(purchase_date)
    .bind(warranty_until)
    .bind(cost)
    .bind(&cost_currency)
    .bind(normalize_optional(req.notes))
    .execute(&mut *tx)
    .await;

    match result {
        Ok(_) => {}
        Err(err) if is_unique_violation(&err) => {
            return Err(ApiError::conflict(
                "INVENTORY_NUMBER_TAKEN",
                "Asset with this inventory number already exists",
            ));
        }
        Err(err) => return Err(ApiError::internal(err)),
    }

    sqlx::query(
        "INSERT INTO events (id, entity_type, entity_id, event_type, actor_id, payload)
         VALUES ($1, 'asset', $2, 'created', $3, $4)",
    )
    .bind(Uuid::now_v7())
    .bind(id)
    .bind(user.id)
    .bind(json!({ "short_code": short_code, "inventory_number": inventory_number }))
    .execute(&mut *tx)
    .await
    .map_err(ApiError::internal)?;

    tx.commit().await.map_err(ApiError::internal)?;

    let asset = fetch_asset(&state, id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    Ok(Json(json!({ "data": asset })))
}

#[derive(Deserialize)]
pub struct UpdateAssetRequest {
    name: Option<String>,
    #[serde(rename = "type")]
    asset_type: Option<String>,
    status: Option<String>,
    location_id: Option<Uuid>,
    inventory_number: Option<String>,
    serial_number: Option<String>,
    manufacturer: Option<String>,
    model: Option<String>,
    #[serde(default, deserialize_with = "deserialize_optional_option")]
    employee_id: Option<Option<Uuid>>,
    #[serde(default, deserialize_with = "deserialize_optional_option")]
    department_id: Option<Option<Uuid>>,
    attrs: Option<Value>,
    purchase_date: Option<String>,
    warranty_until: Option<String>,
    #[serde(default, deserialize_with = "deserialize_optional_option")]
    cost: Option<Option<f64>>,
    cost_currency: Option<String>,
    notes: Option<String>,
}

pub async fn update_asset(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateAssetRequest>,
) -> Result<Json<Value>, ApiError> {
    user.require_admin()?;

    let row = sqlx::query(
        "SELECT name, type, status, location_id, inventory_number, serial_number,
                manufacturer, model, employee_id, department_id, attrs,
                purchase_date, warranty_until, cost::float8 AS cost, cost_currency, notes
         FROM assets WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(&state.pool)
    .await
    .map_err(ApiError::internal)?
    .ok_or_else(ApiError::not_found)?;

    let current_name: String = row.try_get("name").map_err(ApiError::internal)?;
    let current_type: String = row.try_get("type").map_err(ApiError::internal)?;
    let current_status: String = row.try_get("status").map_err(ApiError::internal)?;
    if current_status == "written_off" {
        return Err(ApiError::conflict(
            "ASSET_WRITTEN_OFF",
            "Written-off asset is read-only",
        ));
    }
    let current_location_id: Uuid = row.try_get("location_id").map_err(ApiError::internal)?;
    let current_inventory: Option<String> = row
        .try_get("inventory_number")
        .map_err(ApiError::internal)?;
    let current_serial: Option<String> =
        row.try_get("serial_number").map_err(ApiError::internal)?;
    let current_manufacturer: Option<String> =
        row.try_get("manufacturer").map_err(ApiError::internal)?;
    let current_model: Option<String> = row.try_get("model").map_err(ApiError::internal)?;
    let current_employee: Option<Uuid> = row.try_get("employee_id").map_err(ApiError::internal)?;
    let current_department: Option<Uuid> =
        row.try_get("department_id").map_err(ApiError::internal)?;
    let current_attrs: Value = row.try_get("attrs").map_err(ApiError::internal)?;
    let current_purchase: Option<NaiveDate> =
        row.try_get("purchase_date").map_err(ApiError::internal)?;
    let current_warranty: Option<NaiveDate> =
        row.try_get("warranty_until").map_err(ApiError::internal)?;
    let current_cost: Option<f64> = row.try_get("cost").map_err(ApiError::internal)?;
    let current_currency: String = row.try_get("cost_currency").map_err(ApiError::internal)?;
    let current_notes: Option<String> = row.try_get("notes").map_err(ApiError::internal)?;

    let name = match req.name {
        Some(value) => {
            let trimmed = value.trim().to_string();
            if trimmed.is_empty() {
                return Err(ApiError::validation("Asset name is required"));
            }
            trimmed
        }
        None => current_name,
    };
    let asset_type = req.asset_type.unwrap_or_else(|| current_type.clone());
    validate_asset_type(&asset_type)?;
    let status = req.status.unwrap_or_else(|| current_status.clone());
    validate_asset_status(&status)?;
    let location_id = req.location_id.unwrap_or(current_location_id);
    if location_id != current_location_id {
        validate_location_exists(&state, location_id).await?;
    }

    let employee_id = match req.employee_id {
        Some(value) => value,
        None => current_employee,
    };
    let department_id = match req.department_id {
        Some(value) => value,
        None => current_department,
    };
    if employee_id != current_employee || department_id != current_department {
        validate_asset_responsible(&state, employee_id, department_id).await?;
    }

    let inventory_number = match req.inventory_number {
        Some(value) => normalize_inventory(Some(value)),
        None => current_inventory,
    };
    let serial_number = match req.serial_number {
        Some(value) => normalize_optional(Some(value)),
        None => current_serial,
    };
    let manufacturer = match req.manufacturer {
        Some(value) => normalize_optional(Some(value)),
        None => current_manufacturer,
    };
    let model = match req.model {
        Some(value) => normalize_optional(Some(value)),
        None => current_model,
    };
    let attrs = req.attrs.unwrap_or(current_attrs);
    if !attrs.is_object() {
        return Err(ApiError::validation("attrs must be a JSON object"));
    }
    let purchase_date = match req.purchase_date {
        Some(value) => parse_date(Some(value), "purchase_date")?,
        None => current_purchase,
    };
    let warranty_until = match req.warranty_until {
        Some(value) => parse_date(Some(value), "warranty_until")?,
        None => current_warranty,
    };
    let cost = match req.cost {
        Some(value) => parse_cost_text(value)?,
        None => current_cost.map(|value| format!("{value:.2}")),
    };
    let cost_currency = match req.cost_currency {
        Some(value) => {
            let trimmed = value.trim().to_uppercase();
            if trimmed.chars().count() != 3 {
                return Err(ApiError::validation(
                    "cost_currency must be a 3-letter ISO code",
                ));
            }
            trimmed
        }
        None => current_currency,
    };
    let notes = match req.notes {
        Some(value) => normalize_optional(Some(value)),
        None => current_notes,
    };

    let mut tx = state.pool.begin().await.map_err(ApiError::internal)?;
    let result = sqlx::query(
        "UPDATE assets
         SET name = $1, type = $2, status = $3, location_id = $4,
             inventory_number = $5, serial_number = $6, manufacturer = $7, model = $8,
             employee_id = $9, department_id = $10, attrs = $11,
             purchase_date = $12, warranty_until = $13,
             cost = $14::numeric(14, 2), cost_currency = $15, notes = $16,
             updated_at = now()
         WHERE id = $17",
    )
    .bind(&name)
    .bind(&asset_type)
    .bind(&status)
    .bind(location_id)
    .bind(&inventory_number)
    .bind(&serial_number)
    .bind(&manufacturer)
    .bind(&model)
    .bind(employee_id)
    .bind(department_id)
    .bind(&attrs)
    .bind(purchase_date)
    .bind(warranty_until)
    .bind(&cost)
    .bind(&cost_currency)
    .bind(&notes)
    .bind(id)
    .execute(&mut *tx)
    .await;

    match result {
        Ok(_) => {}
        Err(err) if is_unique_violation(&err) => {
            return Err(ApiError::conflict(
                "INVENTORY_NUMBER_TAKEN",
                "Asset with this inventory number already exists",
            ));
        }
        Err(err) => return Err(ApiError::internal(err)),
    }

    sqlx::query(
        "INSERT INTO events (id, entity_type, entity_id, event_type, actor_id, payload)
         VALUES ($1, 'asset', $2, 'updated', $3, '{}'::jsonb)",
    )
    .bind(Uuid::now_v7())
    .bind(id)
    .bind(user.id)
    .execute(&mut *tx)
    .await
    .map_err(ApiError::internal)?;

    tx.commit().await.map_err(ApiError::internal)?;

    let asset = fetch_asset(&state, id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    Ok(Json(json!({ "data": asset })))
}
