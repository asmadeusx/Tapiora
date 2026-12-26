use axum::{
    Json,
    extract::{Path, Query, State},
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Deserializer, de::DeserializeOwned};
use serde_json::{Value, json};
use sqlx::{Row, postgres::PgRow};
use uuid::Uuid;

use super::{ApiError, AppState, auth::CurrentUser};

fn deserialize_double_option<'de, D, T>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned,
{
    Option::<T>::deserialize(deserializer).map(Some)
}

#[derive(Deserialize)]
pub struct ListEmployeesQuery {
    page: Option<i64>,
    per_page: Option<i64>,
    sort: Option<String>,
    order: Option<String>,
    q: Option<String>,
}

fn employee_json(row: &PgRow) -> Result<Value, sqlx::Error> {
    Ok(json!({
        "id": row.try_get::<Uuid, _>("id")?,
        "full_name": row.try_get::<String, _>("full_name")?,
        "position": row.try_get::<Option<String>, _>("position")?,
        "department_id": row.try_get::<Option<Uuid>, _>("department_id")?,
        "department_name": row.try_get::<Option<String>, _>("department_name")?,
        "tab_number": row.try_get::<Option<String>, _>("tab_number")?,
        "email": row.try_get::<Option<String>, _>("email")?,
        "phone": row.try_get::<Option<String>, _>("phone")?,
        "is_active": row.try_get::<bool, _>("is_active")?,
        "created_at": row.try_get::<DateTime<Utc>, _>("created_at")?,
        "updated_at": row.try_get::<DateTime<Utc>, _>("updated_at")?,
    }))
}

const EMPLOYEE_SELECT: &str =
    "SELECT e.id, e.full_name, e.position, e.department_id, l.name AS department_name,
        e.tab_number, e.email, e.phone, e.is_active, e.created_at, e.updated_at
 FROM employees e
 LEFT JOIN locations l ON l.id = e.department_id AND l.type = 'department'";

async fn fetch_employee(state: &AppState, id: Uuid) -> Result<Option<Value>, ApiError> {
    let sql = format!("{EMPLOYEE_SELECT} WHERE e.id = $1");
    let row = sqlx::query(&sql)
        .bind(id)
        .fetch_optional(&state.pool)
        .await
        .map_err(ApiError::internal)?;
    match row {
        Some(row) => Ok(Some(employee_json(&row).map_err(ApiError::internal)?)),
        None => Ok(None),
    }
}

pub async fn list_employees(
    State(state): State<AppState>,
    _user: CurrentUser,
    Query(params): Query<ListEmployeesQuery>,
) -> Result<Json<Value>, ApiError> {
    let per_page = match params.per_page.unwrap_or(50) {
        25 | 50 | 100 => params.per_page.unwrap_or(50),
        _ => 50,
    };
    let page = params.page.unwrap_or(1).max(1);

    let sort_column = match params.sort.as_deref().unwrap_or("updated_at") {
        "full_name" => "e.full_name",
        "position" => "e.position",
        "department" => "l.name",
        "tab_number" => "e.tab_number",
        "email" => "e.email",
        "phone" => "e.phone",
        "is_active" => "e.is_active",
        "created_at" => "e.created_at",
        "updated_at" => "e.updated_at",
        _ => "e.updated_at",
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

    let total: i64 = sqlx::query_scalar(
        "SELECT count(*)
         FROM employees e
         LEFT JOIN locations l ON l.id = e.department_id AND l.type = 'department'
         WHERE $1::text IS NULL
            OR e.full_name ILIKE $1
            OR COALESCE(e.position, '') ILIKE $1
            OR COALESCE(e.tab_number, '') ILIKE $1
            OR COALESCE(e.email, '') ILIKE $1
            OR COALESCE(e.phone, '') ILIKE $1
            OR COALESCE(l.name, '') ILIKE $1",
    )
    .bind(&pattern)
    .fetch_one(&state.pool)
    .await
    .map_err(ApiError::internal)?;

    let offset = (page - 1) * per_page;
    let sql = format!(
        "{EMPLOYEE_SELECT}
         WHERE $1::text IS NULL
            OR e.full_name ILIKE $1
            OR COALESCE(e.position, '') ILIKE $1
            OR COALESCE(e.tab_number, '') ILIKE $1
            OR COALESCE(e.email, '') ILIKE $1
            OR COALESCE(e.phone, '') ILIKE $1
            OR COALESCE(l.name, '') ILIKE $1
         ORDER BY {sort_column} {direction} NULLS LAST, e.id {direction}
         LIMIT $2 OFFSET $3"
    );
    let rows = sqlx::query(&sql)
        .bind(&pattern)
        .bind(per_page)
        .bind(offset)
        .fetch_all(&state.pool)
        .await
        .map_err(ApiError::internal)?;

    let mut data = Vec::with_capacity(rows.len());
    for row in &rows {
        data.push(employee_json(row).map_err(ApiError::internal)?);
    }

    Ok(Json(json!({
        "data": data,
        "meta": { "page": page, "per_page": per_page, "total": total }
    })))
}

pub async fn get_employee(
    State(state): State<AppState>,
    _user: CurrentUser,
    Path(id): Path<Uuid>,
) -> Result<Json<Value>, ApiError> {
    let employee = fetch_employee(&state, id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    Ok(Json(json!({ "data": employee })))
}

#[derive(Deserialize)]
pub struct CreateEmployeeRequest {
    full_name: String,
    position: Option<String>,
    department_id: Option<Uuid>,
    tab_number: Option<String>,
    email: Option<String>,
    phone: Option<String>,
}

fn normalize_optional(value: Option<String>) -> Option<String> {
    value
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn validate_email(value: &Option<String>) -> Result<(), ApiError> {
    if let Some(email) = value
        && (email.len() > 254 || !email.contains('@'))
    {
        return Err(ApiError::validation("Invalid email"));
    }
    Ok(())
}

async fn validate_department(
    state: &AppState,
    department_id: Option<Uuid>,
) -> Result<(), ApiError> {
    if let Some(id) = department_id {
        let valid: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM locations WHERE id = $1 AND type = 'department' AND is_active = true)",
        )
        .bind(id)
        .fetch_one(&state.pool)
        .await
        .map_err(ApiError::internal)?;
        if !valid {
            return Err(ApiError::validation(
                "Department must be an active location of type department",
            ));
        }
    }
    Ok(())
}

pub async fn create_employee(
    State(state): State<AppState>,
    user: CurrentUser,
    Json(req): Json<CreateEmployeeRequest>,
) -> Result<Json<Value>, ApiError> {
    user.require_admin()?;

    let full_name = req.full_name.trim().to_string();
    if full_name.is_empty() {
        return Err(ApiError::validation("Full name is required"));
    }
    let position = normalize_optional(req.position);
    let tab_number = normalize_optional(req.tab_number);
    let email = normalize_optional(req.email);
    let phone = normalize_optional(req.phone);
    validate_email(&email)?;
    validate_department(&state, req.department_id).await?;

    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO employees (id, full_name, position, department_id, tab_number, email, phone)
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(id)
    .bind(&full_name)
    .bind(&position)
    .bind(req.department_id)
    .bind(&tab_number)
    .bind(&email)
    .bind(&phone)
    .execute(&state.pool)
    .await
    .map_err(ApiError::internal)?;

    let employee = fetch_employee(&state, id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    Ok(Json(json!({ "data": employee })))
}

#[derive(Deserialize)]
pub struct UpdateEmployeeRequest {
    full_name: Option<String>,
    position: Option<String>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    department_id: Option<Option<Uuid>>,
    tab_number: Option<String>,
    email: Option<String>,
    phone: Option<String>,
    is_active: Option<bool>,
}

pub async fn update_employee(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateEmployeeRequest>,
) -> Result<Json<Value>, ApiError> {
    user.require_admin()?;

    let row = sqlx::query(
        "SELECT full_name, position, department_id, tab_number, email, phone, is_active
         FROM employees WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(&state.pool)
    .await
    .map_err(ApiError::internal)?
    .ok_or_else(ApiError::not_found)?;

    let current_full_name: String = row.try_get("full_name").map_err(ApiError::internal)?;
    let current_position: Option<String> = row.try_get("position").map_err(ApiError::internal)?;
    let current_department_id: Option<Uuid> =
        row.try_get("department_id").map_err(ApiError::internal)?;
    let current_tab_number: Option<String> =
        row.try_get("tab_number").map_err(ApiError::internal)?;
    let current_email: Option<String> = row.try_get("email").map_err(ApiError::internal)?;
    let current_phone: Option<String> = row.try_get("phone").map_err(ApiError::internal)?;
    let current_active: bool = row.try_get("is_active").map_err(ApiError::internal)?;

    let full_name = match req.full_name {
        Some(value) => {
            let trimmed = value.trim().to_string();
            if trimmed.is_empty() {
                return Err(ApiError::validation("Full name is required"));
            }
            trimmed
        }
        None => current_full_name,
    };
    let position = match req.position {
        Some(value) => normalize_optional(Some(value)),
        None => current_position,
    };
    let department_id = match req.department_id {
        Some(value) => value,
        None => current_department_id,
    };
    let tab_number = match req.tab_number {
        Some(value) => normalize_optional(Some(value)),
        None => current_tab_number,
    };
    let email = match req.email {
        Some(value) => normalize_optional(Some(value)),
        None => current_email,
    };
    let phone = match req.phone {
        Some(value) => normalize_optional(Some(value)),
        None => current_phone,
    };
    let is_active = req.is_active.unwrap_or(current_active);

    validate_email(&email)?;
    validate_department(&state, department_id).await?;

    sqlx::query(
        "UPDATE employees
         SET full_name = $1, position = $2, department_id = $3, tab_number = $4,
             email = $5, phone = $6, is_active = $7, updated_at = now()
         WHERE id = $8",
    )
    .bind(&full_name)
    .bind(&position)
    .bind(department_id)
    .bind(&tab_number)
    .bind(&email)
    .bind(&phone)
    .bind(is_active)
    .bind(id)
    .execute(&state.pool)
    .await
    .map_err(ApiError::internal)?;

    let employee = fetch_employee(&state, id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    Ok(Json(json!({ "data": employee })))
}

/// Soft-delete: deactivates employee; hard delete is never used.
pub async fn deactivate_employee(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
) -> Result<Json<Value>, ApiError> {
    user.require_admin()?;

    let result =
        sqlx::query("UPDATE employees SET is_active = false, updated_at = now() WHERE id = $1")
            .bind(id)
            .execute(&state.pool)
            .await
            .map_err(ApiError::internal)?;

    if result.rows_affected() == 0 {
        return Err(ApiError::not_found());
    }

    let employee = fetch_employee(&state, id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    Ok(Json(json!({ "data": employee })))
}
