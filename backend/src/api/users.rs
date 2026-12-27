use axum::{
    Json,
    extract::{Path, State},
};
use rand::distributions::{Alphanumeric, DistString};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::{Row, postgres::PgRow};
use uuid::Uuid;

use super::{
    ApiError, AppState,
    auth::{CurrentUser, is_unique_violation},
    password_policy,
};
use crate::domain::password::{hash_password, validate_password};

fn user_json(row: &PgRow) -> Result<Value, sqlx::Error> {
    Ok(json!({
        "id": row.try_get::<Uuid, _>("id")?,
        "email": row.try_get::<String, _>("email")?,
        "full_name": row.try_get::<Option<String>, _>("full_name")?,
        "role": row.try_get::<String, _>("role")?,
        "employee_id": row.try_get::<Option<Uuid>, _>("employee_id")?,
        "employee_name": row.try_get::<Option<String>, _>("employee_name")?,
        "theme": row.try_get::<String, _>("theme")?,
        "language": row.try_get::<String, _>("language")?,
        "is_active": row.try_get::<bool, _>("is_active")?,
        "created_at": row.try_get::<chrono::DateTime<chrono::Utc>, _>("created_at")?,
    }))
}

const USER_SELECT: &str = "SELECT u.id, u.email, u.full_name, u.role, u.employee_id,
        e.full_name AS employee_name, u.theme, u.language, u.is_active, u.created_at
 FROM users u
 LEFT JOIN employees e ON e.id = u.employee_id";

fn validate_email(email: &str) -> Result<String, ApiError> {
    let email = email.trim().to_lowercase();
    if email.is_empty() || email.len() > 254 || !email.contains('@') {
        return Err(ApiError::validation("Invalid email"));
    }
    Ok(email)
}

fn validate_role(role: &str) -> Result<(), ApiError> {
    if matches!(role, "admin" | "readonly" | "employee") {
        Ok(())
    } else {
        Err(ApiError::validation(
            "Role must be admin, readonly or employee",
        ))
    }
}

async fn validate_employee(state: &AppState, employee_id: Option<Uuid>) -> Result<(), ApiError> {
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
    Ok(())
}

fn validate_employee_role(role: &str, employee_id: Option<Uuid>) -> Result<(), ApiError> {
    if role == "employee" && employee_id.is_none() {
        return Err(ApiError::validation(
            "Employee role requires an employee record",
        ));
    }
    Ok(())
}

fn deserialize_optional_option<'de, D, T>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::de::DeserializeOwned,
{
    Option::<T>::deserialize(deserializer).map(Some)
}

async fn hash_async(password: String) -> Result<String, ApiError> {
    tokio::task::spawn_blocking(move || hash_password(&password))
        .await
        .map_err(ApiError::internal)?
        .map_err(ApiError::internal)
}

pub async fn list_users(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<Json<Value>, ApiError> {
    user.require_admin()?;

    let sql = format!("{USER_SELECT} ORDER BY u.created_at ASC");
    let rows = sqlx::query(&sql)
        .fetch_all(&state.pool)
        .await
        .map_err(ApiError::internal)?;

    let mut data = Vec::with_capacity(rows.len());
    for row in &rows {
        data.push(user_json(row).map_err(ApiError::internal)?);
    }
    let total = data.len();

    Ok(Json(json!({
        "data": data,
        "meta": { "page": 1, "per_page": 50, "total": total }
    })))
}

#[derive(Deserialize)]
pub struct CreateUserRequest {
    email: String,
    password: String,
    full_name: Option<String>,
    role: String,
    employee_id: Option<Uuid>,
}

pub async fn create_user(
    State(state): State<AppState>,
    user: CurrentUser,
    Json(req): Json<CreateUserRequest>,
) -> Result<Json<Value>, ApiError> {
    user.require_admin()?;

    let email = validate_email(&req.email)?;
    validate_role(&req.role)?;
    validate_employee_role(&req.role, req.employee_id)?;
    validate_employee(&state, req.employee_id).await?;
    password_policy::validate_new_password(&state.pool, &req.password).await?;

    let hash = hash_async(req.password).await?;
    let id = Uuid::now_v7();
    let full_name = req
        .full_name
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());

    let result = sqlx::query(
        "INSERT INTO users (id, email, password_hash, full_name, role, employee_id)
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(id)
    .bind(&email)
    .bind(&hash)
    .bind(&full_name)
    .bind(&req.role)
    .bind(req.employee_id)
    .execute(&state.pool)
    .await;

    match result {
        Ok(_) => {}
        Err(err) if is_unique_violation(&err) => {
            return Err(ApiError::conflict("EMAIL_TAKEN", "Email is already in use"));
        }
        Err(err) => return Err(ApiError::internal(err)),
    }

    let sql = format!("{USER_SELECT} WHERE u.id = $1");
    let row = sqlx::query(&sql)
        .bind(id)
        .fetch_one(&state.pool)
        .await
        .map_err(ApiError::internal)?;

    Ok(Json(
        json!({ "data": user_json(&row).map_err(ApiError::internal)? }),
    ))
}

#[derive(Deserialize)]
pub struct UpdateUserRequest {
    full_name: Option<String>,
    role: Option<String>,
    is_active: Option<bool>,
    #[serde(default, deserialize_with = "deserialize_optional_option")]
    employee_id: Option<Option<Uuid>>,
}

pub async fn update_user(
    State(state): State<AppState>,
    actor: CurrentUser,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateUserRequest>,
) -> Result<Json<Value>, ApiError> {
    actor.require_admin()?;

    let row = sqlx::query(
        "SELECT id, email, full_name, role, theme, language, employee_id, is_active, created_at
         FROM users WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(&state.pool)
    .await
    .map_err(ApiError::internal)?
    .ok_or_else(ApiError::not_found)?;

    let current_role: String = row.try_get("role").map_err(ApiError::internal)?;
    let current_active: bool = row.try_get("is_active").map_err(ApiError::internal)?;
    let current_full_name: Option<String> = row.try_get("full_name").map_err(ApiError::internal)?;
    let current_employee: Option<Uuid> = row.try_get("employee_id").map_err(ApiError::internal)?;

    let new_role = req.role.unwrap_or(current_role);
    validate_role(&new_role)?;
    let new_active = req.is_active.unwrap_or(current_active);
    let new_full_name = match req.full_name {
        Some(value) => {
            let trimmed = value.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            }
        }
        None => current_full_name,
    };
    let new_employee = match req.employee_id {
        Some(value) => value,
        None => current_employee,
    };
    validate_employee_role(&new_role, new_employee)?;
    validate_employee(&state, new_employee).await?;

    if id == actor.id && (!new_active || new_role != "admin") {
        return Err(ApiError::bad_request(
            "CANNOT_MODIFY_SELF",
            "You cannot deactivate or demote your own account",
        ));
    }

    sqlx::query(
        "UPDATE users
         SET full_name = $1, role = $2, is_active = $3, employee_id = $4, updated_at = now()
         WHERE id = $5",
    )
    .bind(&new_full_name)
    .bind(&new_role)
    .bind(new_active)
    .bind(new_employee)
    .bind(id)
    .execute(&state.pool)
    .await
    .map_err(ApiError::internal)?;

    if !new_active {
        sqlx::query("DELETE FROM sessions WHERE user_id = $1")
            .bind(id)
            .execute(&state.pool)
            .await
            .map_err(ApiError::internal)?;
    }

    let sql = format!("{USER_SELECT} WHERE u.id = $1");
    let row = sqlx::query(&sql)
        .bind(id)
        .fetch_one(&state.pool)
        .await
        .map_err(ApiError::internal)?;

    Ok(Json(
        json!({ "data": user_json(&row).map_err(ApiError::internal)? }),
    ))
}

fn generate_temp_password() -> String {
    loop {
        let suffix = Alphanumeric.sample_string(&mut rand::thread_rng(), 10);
        let candidate = format!("Tmp-{suffix}");
        if validate_password(&candidate).is_ok() {
            return candidate;
        }
    }
}

pub async fn reset_temp_password(
    State(state): State<AppState>,
    actor: CurrentUser,
    Path(id): Path<Uuid>,
) -> Result<Json<Value>, ApiError> {
    actor.require_admin()?;

    let exists = sqlx::query_scalar::<_, bool>("SELECT EXISTS(SELECT 1 FROM users WHERE id = $1)")
        .bind(id)
        .fetch_one(&state.pool)
        .await
        .map_err(ApiError::internal)?;

    if !exists {
        return Err(ApiError::not_found());
    }

    let temp_password = generate_temp_password();
    let hash = hash_async(temp_password.clone()).await?;
    let policy = password_policy::load_policy(&state.pool)
        .await
        .map_err(ApiError::internal)?;
    let current_hash = password_policy::current_password_hash(&state.pool, id).await?;

    let mut tx = state.pool.begin().await.map_err(ApiError::internal)?;
    password_policy::record_password_change(
        &mut tx,
        id,
        current_hash.as_deref(),
        &hash,
        policy.history_count,
    )
    .await
    .map_err(ApiError::internal)?;
    sqlx::query("DELETE FROM sessions WHERE user_id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(ApiError::internal)?;
    tx.commit().await.map_err(ApiError::internal)?;

    Ok(Json(json!({
        "data": { "temporary_password": temp_password }
    })))
}
