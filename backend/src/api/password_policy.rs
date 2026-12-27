use chrono::{DateTime, Duration, Utc};
use sqlx::{PgPool, Row};
use uuid::Uuid;

use super::ApiError;
use crate::domain::password::{
    PasswordList, PasswordPolicy, validate_password_with_policy, verify_password,
};

async fn setting_text(pool: &PgPool, key: &str) -> Option<String> {
    sqlx::query_scalar("SELECT value #>> '{}' FROM settings WHERE key = $1")
        .bind(key)
        .fetch_optional(pool)
        .await
        .ok()
        .flatten()
}

async fn setting_i64(pool: &PgPool, key: &str, default: i64) -> i64 {
    sqlx::query_scalar("SELECT (value #>> '{}')::bigint FROM settings WHERE key = $1")
        .bind(key)
        .fetch_optional(pool)
        .await
        .ok()
        .flatten()
        .unwrap_or(default)
}

pub async fn load_policy(pool: &PgPool) -> Result<PasswordPolicy, sqlx::Error> {
    let level = setting_text(pool, "password_policy_level")
        .await
        .unwrap_or_else(|| "top1000".to_string());
    let min_length = setting_i64(pool, "password_min_length", 4)
        .await
        .clamp(4, 128) as usize;
    let history_count = setting_i64(pool, "password_history_count", 5)
        .await
        .clamp(0, 20) as usize;
    Ok(PasswordPolicy {
        min_length,
        list: PasswordList::from_setting(&level),
        history_count,
    })
}

pub async fn validate_new_password(
    pool: &PgPool,
    password: &str,
) -> Result<PasswordPolicy, ApiError> {
    let policy = load_policy(pool).await.map_err(ApiError::internal)?;
    validate_password_with_policy(password, &policy)
        .map_err(|message| ApiError::bad_request("WEAK_PASSWORD", message))?;
    Ok(policy)
}

pub fn is_expired(changed_at: DateTime<Utc>, expiry_days: i64) -> bool {
    if expiry_days <= 0 {
        return false;
    }
    Utc::now() > changed_at + Duration::days(expiry_days)
}

pub async fn check_password_history(
    pool: &PgPool,
    user_id: Uuid,
    password: &str,
    current_hash: Option<&str>,
    history_count: usize,
) -> Result<(), ApiError> {
    if let Some(hash) = current_hash
        && verify_password(password, hash)
    {
        return Err(ApiError::bad_request(
            "PASSWORD_REUSED",
            "New password must differ from the current password",
        ));
    }
    if history_count == 0 {
        return Ok(());
    }
    let hashes: Vec<String> = sqlx::query_scalar(
        "SELECT password_hash FROM password_history
         WHERE user_id = $1 ORDER BY created_at DESC LIMIT $2",
    )
    .bind(user_id)
    .bind(history_count as i64)
    .fetch_all(pool)
    .await
    .map_err(ApiError::internal)?;
    if hashes.iter().any(|hash| verify_password(password, hash)) {
        return Err(ApiError::bad_request(
            "PASSWORD_REUSED",
            "Password was used recently; choose a new password",
        ));
    }
    Ok(())
}

pub async fn record_password_change(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_id: Uuid,
    old_hash: Option<&str>,
    new_hash: &str,
    history_count: usize,
) -> Result<(), sqlx::Error> {
    if let Some(old_hash) = old_hash {
        sqlx::query(
            "INSERT INTO password_history (id, user_id, password_hash) VALUES ($1, $2, $3)",
        )
        .bind(Uuid::now_v7())
        .bind(user_id)
        .bind(old_hash)
        .execute(&mut **tx)
        .await?;
    }
    sqlx::query(
        "DELETE FROM password_history
         WHERE user_id = $1 AND id NOT IN (
             SELECT id FROM password_history
             WHERE user_id = $1 ORDER BY created_at DESC LIMIT $2
         )",
    )
    .bind(user_id)
    .bind(history_count as i64)
    .execute(&mut **tx)
    .await?;
    sqlx::query(
        "UPDATE users SET password_hash = $1, password_changed_at = now(), updated_at = now()
         WHERE id = $2",
    )
    .bind(new_hash)
    .bind(user_id)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub async fn current_password_hash(
    pool: &PgPool,
    user_id: Uuid,
) -> Result<Option<String>, ApiError> {
    let row = sqlx::query("SELECT password_hash FROM users WHERE id = $1")
        .bind(user_id)
        .fetch_optional(pool)
        .await
        .map_err(ApiError::internal)?;
    match row {
        Some(row) => Ok(Some(
            row.try_get("password_hash").map_err(ApiError::internal)?,
        )),
        None => Ok(None),
    }
}
