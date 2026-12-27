use axum::{
    Json,
    extract::{Path, Query, State},
};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Deserializer, de::DeserializeOwned};
use serde_json::{Value, json};
use sqlx::{Row, postgres::PgRow};
use uuid::Uuid;

use super::{ApiError, AppState, auth::CurrentUser};

const LICENSE_SELECT: &str = "SELECT l.id, l.name, l.vendor, l.license_key, l.license_type,
        l.seats, l.expires_at, l.asset_id, a.name AS asset_name, l.employee_id,
        e.full_name AS employee_name, l.notes, l.is_active, l.created_at, l.updated_at
 FROM licenses l
 LEFT JOIN assets a ON a.id = l.asset_id
 LEFT JOIN employees e ON e.id = l.employee_id";

fn deserialize_optional_option<'de, D, T>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned,
{
    Option::<T>::deserialize(deserializer).map(Some)
}

fn license_json(row: &PgRow) -> Result<Value, sqlx::Error> {
    Ok(json!({
        "id": row.try_get::<Uuid, _>("id")?,
        "name": row.try_get::<String, _>("name")?,
        "vendor": row.try_get::<Option<String>, _>("vendor")?,
        "license_key": row.try_get::<Option<String>, _>("license_key")?,
        "license_type": row.try_get::<String, _>("license_type")?,
        "seats": row.try_get::<Option<i32>, _>("seats")?,
        "expires_at": row.try_get::<Option<NaiveDate>, _>("expires_at")?,
        "asset_id": row.try_get::<Option<Uuid>, _>("asset_id")?,
        "asset_name": row.try_get::<Option<String>, _>("asset_name")?,
        "employee_id": row.try_get::<Option<Uuid>, _>("employee_id")?,
        "employee_name": row.try_get::<Option<String>, _>("employee_name")?,
        "notes": row.try_get::<Option<String>, _>("notes")?,
        "is_active": row.try_get::<bool, _>("is_active")?,
        "created_at": row.try_get::<DateTime<Utc>, _>("created_at")?,
        "updated_at": row.try_get::<DateTime<Utc>, _>("updated_at")?,
    }))
}

async fn fetch_license(state: &AppState, id: Uuid) -> Result<Option<Value>, ApiError> {
    let sql = format!("{LICENSE_SELECT} WHERE l.id = $1");
    let row = sqlx::query(&sql)
        .bind(id)
        .fetch_optional(&state.pool)
        .await
        .map_err(ApiError::internal)?;
    match row {
        Some(row) => Ok(Some(license_json(&row).map_err(ApiError::internal)?)),
        None => Ok(None),
    }
}

#[derive(Deserialize)]
pub struct ListLicensesQuery {
    page: Option<i64>,
    per_page: Option<i64>,
    q: Option<String>,
    expiring_days: Option<i32>,
}

pub async fn list_licenses(
    State(state): State<AppState>,
    user: CurrentUser,
    Query(params): Query<ListLicensesQuery>,
) -> Result<Json<Value>, ApiError> {
    if user.role == "employee" {
        return Err(ApiError::forbidden());
    }
    let per_page = match params.per_page.unwrap_or(50) {
        25 | 50 | 100 => params.per_page.unwrap_or(50),
        _ => 50,
    };
    let page = params.page.unwrap_or(1).max(1);
    let pattern = params
        .q
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| format!("%{value}%"));

    let filter = "WHERE ($1::text IS NULL
            OR l.name ILIKE $1
            OR COALESCE(l.vendor, '') ILIKE $1
            OR COALESCE(l.license_key, '') ILIKE $1
            OR COALESCE(l.notes, '') ILIKE $1)
        AND ($2::int IS NULL OR (l.is_active AND l.expires_at IS NOT NULL
            AND l.expires_at >= CURRENT_DATE
            AND l.expires_at <= CURRENT_DATE + $2))";

    let count_sql = format!("SELECT count(*) FROM licenses l {filter}");
    let total: i64 = sqlx::query_scalar(&count_sql)
        .bind(&pattern)
        .bind(params.expiring_days)
        .fetch_one(&state.pool)
        .await
        .map_err(ApiError::internal)?;

    let sql = format!(
        "{LICENSE_SELECT}
         {filter}
         ORDER BY (l.expires_at IS NULL), l.expires_at ASC, lower(l.name) ASC
         LIMIT $3 OFFSET $4"
    );
    let offset = (page - 1) * per_page;
    let rows = sqlx::query(&sql)
        .bind(&pattern)
        .bind(params.expiring_days)
        .bind(per_page)
        .bind(offset)
        .fetch_all(&state.pool)
        .await
        .map_err(ApiError::internal)?;

    let mut data = Vec::with_capacity(rows.len());
    for row in &rows {
        data.push(license_json(row).map_err(ApiError::internal)?);
    }

    Ok(Json(json!({
        "data": data,
        "meta": { "page": page, "per_page": per_page, "total": total }
    })))
}

fn normalize_optional(value: Option<String>) -> Option<String> {
    value
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn parse_date(value: Option<String>) -> Result<Option<NaiveDate>, ApiError> {
    let Some(value) = normalize_optional(value) else {
        return Ok(None);
    };
    NaiveDate::parse_from_str(&value, "%Y-%m-%d")
        .map(Some)
        .map_err(|_| ApiError::validation("Invalid date, expected YYYY-MM-DD"))
}

async fn validate_key(
    result: Result<sqlx::postgres::PgQueryResult, sqlx::Error>,
) -> Result<(), ApiError> {
    match result {
        Ok(_) => Ok(()),
        Err(err) => {
            if let sqlx::Error::Database(db_err) = &err
                && db_err.is_foreign_key_violation()
            {
                return Err(ApiError::validation(
                    "Referenced asset or employee not found",
                ));
            }
            Err(ApiError::internal(err))
        }
    }
}

#[derive(Deserialize)]
pub struct CreateLicenseRequest {
    name: String,
    vendor: Option<String>,
    license_key: Option<String>,
    license_type: Option<String>,
    seats: Option<i32>,
    expires_at: Option<String>,
    asset_id: Option<Uuid>,
    employee_id: Option<Uuid>,
    notes: Option<String>,
}

pub async fn create_license(
    State(state): State<AppState>,
    user: CurrentUser,
    Json(req): Json<CreateLicenseRequest>,
) -> Result<Json<Value>, ApiError> {
    user.require_admin()?;
    let name = req.name.trim().to_string();
    if name.is_empty() {
        return Err(ApiError::validation("License name is required"));
    }
    let license_type = req
        .license_type
        .unwrap_or_else(|| "subscription".to_string());
    if !matches!(
        license_type.as_str(),
        "subscription" | "perpetual" | "other"
    ) {
        return Err(ApiError::validation("Invalid license type"));
    }
    if let Some(seats) = req.seats
        && seats < 0
    {
        return Err(ApiError::validation("Seats must be non-negative"));
    }
    let expires_at = parse_date(req.expires_at)?;
    let id = Uuid::now_v7();
    let result = sqlx::query(
        "INSERT INTO licenses (id, name, vendor, license_key, license_type, seats,
                               expires_at, asset_id, employee_id, notes)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
    )
    .bind(id)
    .bind(&name)
    .bind(normalize_optional(req.vendor))
    .bind(normalize_optional(req.license_key))
    .bind(&license_type)
    .bind(req.seats)
    .bind(expires_at)
    .bind(req.asset_id)
    .bind(req.employee_id)
    .bind(normalize_optional(req.notes))
    .execute(&state.pool)
    .await;
    validate_key(result).await?;

    sqlx::query(
        "INSERT INTO events (id, entity_type, entity_id, event_type, actor_id, payload)
         VALUES ($1, 'license', $2, 'created', $3, $4)",
    )
    .bind(Uuid::now_v7())
    .bind(id)
    .bind(user.id)
    .bind(json!({ "name": name }))
    .execute(&state.pool)
    .await
    .map_err(ApiError::internal)?;

    let license = fetch_license(&state, id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    Ok(Json(json!({ "data": license })))
}

#[derive(Deserialize)]
pub struct UpdateLicenseRequest {
    name: Option<String>,
    vendor: Option<String>,
    license_key: Option<String>,
    license_type: Option<String>,
    seats: Option<i32>,
    #[serde(default, deserialize_with = "deserialize_optional_option")]
    expires_at: Option<Option<String>>,
    #[serde(default, deserialize_with = "deserialize_optional_option")]
    asset_id: Option<Option<Uuid>>,
    #[serde(default, deserialize_with = "deserialize_optional_option")]
    employee_id: Option<Option<Uuid>>,
    notes: Option<String>,
    is_active: Option<bool>,
}

pub async fn update_license(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateLicenseRequest>,
) -> Result<Json<Value>, ApiError> {
    user.require_admin()?;
    let row = sqlx::query(
        "SELECT name, vendor, license_key, license_type, seats, expires_at,
                asset_id, employee_id, notes, is_active
         FROM licenses WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(&state.pool)
    .await
    .map_err(ApiError::internal)?
    .ok_or_else(ApiError::not_found)?;

    let name = match req.name {
        Some(value) => {
            let trimmed = value.trim().to_string();
            if trimmed.is_empty() {
                return Err(ApiError::validation("License name is required"));
            }
            trimmed
        }
        None => row.try_get("name").map_err(ApiError::internal)?,
    };
    let license_type = req.license_type.unwrap_or_else(|| row.get("license_type"));
    if !matches!(
        license_type.as_str(),
        "subscription" | "perpetual" | "other"
    ) {
        return Err(ApiError::validation("Invalid license type"));
    }
    let seats = match req.seats {
        Some(value) => {
            if value < 0 {
                return Err(ApiError::validation("Seats must be non-negative"));
            }
            Some(value)
        }
        None => row.get("seats"),
    };
    let expires_at = match req.expires_at {
        Some(value) => parse_date(value)?,
        None => row.get("expires_at"),
    };
    let asset_id = match req.asset_id {
        Some(value) => value,
        None => row.get("asset_id"),
    };
    let employee_id = match req.employee_id {
        Some(value) => value,
        None => row.get("employee_id"),
    };
    let vendor = match req.vendor {
        Some(value) => normalize_optional(Some(value)),
        None => row.get("vendor"),
    };
    let license_key = match req.license_key {
        Some(value) => normalize_optional(Some(value)),
        None => row.get("license_key"),
    };
    let notes = match req.notes {
        Some(value) => normalize_optional(Some(value)),
        None => row.get("notes"),
    };
    let is_active = req.is_active.unwrap_or_else(|| row.get("is_active"));

    let result = sqlx::query(
        "UPDATE licenses
         SET name = $1, vendor = $2, license_key = $3, license_type = $4, seats = $5,
             expires_at = $6, asset_id = $7, employee_id = $8, notes = $9,
             is_active = $10, updated_at = now()
         WHERE id = $11",
    )
    .bind(&name)
    .bind(&vendor)
    .bind(&license_key)
    .bind(&license_type)
    .bind(seats)
    .bind(expires_at)
    .bind(asset_id)
    .bind(employee_id)
    .bind(&notes)
    .bind(is_active)
    .bind(id)
    .execute(&state.pool)
    .await;
    validate_key(result).await?;

    sqlx::query(
        "INSERT INTO events (id, entity_type, entity_id, event_type, actor_id, payload)
         VALUES ($1, 'license', $2, 'updated', $3, '{}'::jsonb)",
    )
    .bind(Uuid::now_v7())
    .bind(id)
    .bind(user.id)
    .execute(&state.pool)
    .await
    .map_err(ApiError::internal)?;

    let license = fetch_license(&state, id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    Ok(Json(json!({ "data": license })))
}

pub async fn deactivate_license(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
) -> Result<Json<Value>, ApiError> {
    user.require_admin()?;
    let result =
        sqlx::query("UPDATE licenses SET is_active = false, updated_at = now() WHERE id = $1")
            .bind(id)
            .execute(&state.pool)
            .await
            .map_err(ApiError::internal)?;
    if result.rows_affected() == 0 {
        return Err(ApiError::not_found());
    }
    sqlx::query(
        "INSERT INTO events (id, entity_type, entity_id, event_type, actor_id, payload)
         VALUES ($1, 'license', $2, 'deactivated', $3, '{}'::jsonb)",
    )
    .bind(Uuid::now_v7())
    .bind(id)
    .bind(user.id)
    .execute(&state.pool)
    .await
    .map_err(ApiError::internal)?;
    let license = fetch_license(&state, id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    Ok(Json(json!({ "data": license })))
}
