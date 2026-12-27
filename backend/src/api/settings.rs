use axum::{Json, extract::State};
use serde_json::{Map, Value, json};
use uuid::Uuid;

use super::{ApiError, AppState, auth::CurrentUser};

const SETTING_KEYS: [&str; 35] = [
    "organization_name",
    "inventory_format",
    "inventory_number_length",
    "email_enabled",
    "email_smtp_host",
    "email_smtp_port",
    "email_smtp_username",
    "email_smtp_password",
    "email_from_address",
    "email_from_name",
    "warranty_notify_days",
    "notify_webhook_url",
    "notify_telegram_bot_token",
    "notify_telegram_chat_id",
    "scheduled_report_enabled",
    "scheduled_report_period",
    "scheduled_report_recipients",
    "oidc_enabled",
    "oidc_issuer",
    "oidc_client_id",
    "oidc_client_secret",
    "oidc_default_role",
    "ldap_enabled",
    "ldap_url",
    "ldap_base_dn",
    "ldap_user_dn_template",
    "ldap_default_role",
    "public_base_url",
    "last_warranty_notify_date",
    "email_outbox_retention_days",
    "events_retention_days",
    "password_policy_level",
    "password_min_length",
    "password_history_count",
    "password_expiry_days",
];

const SECRET_KEYS: [&str; 3] = [
    "email_smtp_password",
    "notify_telegram_bot_token",
    "oidc_client_secret",
];

fn is_secret(key: &str) -> bool {
    SECRET_KEYS.contains(&key)
}

fn validate_setting(key: &str, value: &Value) -> Result<(), String> {
    match key {
        "inventory_format" => match value.as_str() {
            Some("with_org_code" | "without_org_code") => Ok(()),
            _ => Err("inventory_format must be with_org_code or without_org_code".into()),
        },
        "inventory_number_length" => match value.as_i64() {
            Some(length) if (6..=32).contains(&length) => Ok(()),
            _ => Err("inventory_number_length must be between 6 and 32".into()),
        },
        "email_outbox_retention_days" | "events_retention_days" => match value.as_i64() {
            Some(days) if (0..=36500).contains(&days) => Ok(()),
            _ => Err(format!("{key} must be between 0 and 36500")),
        },
        "password_policy_level" => match value.as_str() {
            Some("top1000" | "top10000") => Ok(()),
            _ => Err("password_policy_level must be top1000 or top10000".into()),
        },
        "password_min_length" => match value.as_i64() {
            Some(length) if (4..=128).contains(&length) => Ok(()),
            _ => Err("password_min_length must be between 4 and 128".into()),
        },
        "password_history_count" => match value.as_i64() {
            Some(count) if (0..=20).contains(&count) => Ok(()),
            _ => Err("password_history_count must be between 0 and 20".into()),
        },
        "password_expiry_days" => match value.as_i64() {
            Some(days) if (0..=3650).contains(&days) => Ok(()),
            _ => Err("password_expiry_days must be between 0 and 3650".into()),
        },
        "email_smtp_port" => match value.as_i64() {
            Some(port) if (1..=65535).contains(&port) => Ok(()),
            _ => Err("email_smtp_port must be 1..65535".into()),
        },
        "warranty_notify_days" => match value.as_array() {
            Some(items)
                if items
                    .iter()
                    .all(|item| item.as_i64().is_some_and(|days| (1..=3650).contains(&days))) =>
            {
                Ok(())
            }
            _ => Err("warranty_notify_days must be an array of positive days".into()),
        },
        "scheduled_report_period" => match value.as_str() {
            Some("daily" | "weekly") => Ok(()),
            _ => Err("scheduled_report_period must be daily or weekly".into()),
        },
        "oidc_default_role" | "ldap_default_role" => match value.as_str() {
            Some("readonly" | "employee") => Ok(()),
            _ => Err("default role must be readonly or employee".into()),
        },
        "email_enabled" | "scheduled_report_enabled" | "oidc_enabled" | "ldap_enabled" => {
            match value {
                Value::Bool(_) => Ok(()),
                _ => Err(format!("{key} must be boolean")),
            }
        }
        "email_smtp_password"
        | "notify_webhook_url"
        | "notify_telegram_bot_token"
        | "notify_telegram_chat_id"
        | "email_smtp_host"
        | "email_smtp_username"
        | "email_from_address"
        | "email_from_name"
        | "scheduled_report_recipients"
        | "oidc_issuer"
        | "oidc_client_id"
        | "oidc_client_secret"
        | "ldap_url"
        | "ldap_base_dn"
        | "ldap_user_dn_template"
        | "organization_name" => match value {
            Value::Null | Value::String(_) => Ok(()),
            _ => Err(format!("{key} must be a string")),
        },
        _ => Ok(()),
    }
}

async fn read_settings(state: &AppState) -> Result<Map<String, Value>, ApiError> {
    let rows = sqlx::query("SELECT key, value FROM settings WHERE key = ANY($1)")
        .bind(&SETTING_KEYS[..])
        .fetch_all(&state.pool)
        .await
        .map_err(ApiError::internal)?;
    let mut map = Map::new();
    for row in &rows {
        use sqlx::Row;
        let key: String = row.try_get("key").map_err(ApiError::internal)?;
        let value: Value = row.try_get("value").map_err(ApiError::internal)?;
        if is_secret(&key) {
            let is_set = value.as_str().is_some_and(|text| !text.trim().is_empty());
            map.insert(key.clone(), Value::String(String::new()));
            map.insert(format!("{key}_set"), Value::Bool(is_set));
        } else {
            map.insert(key, value);
        }
    }
    Ok(map)
}

pub async fn get_settings(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<Json<Value>, ApiError> {
    user.require_admin()?;
    let map = read_settings(&state).await?;
    Ok(Json(json!({ "data": map })))
}

pub async fn get_basic_settings(
    State(state): State<AppState>,
    _user: CurrentUser,
) -> Result<Json<Value>, ApiError> {
    let rows = sqlx::query(
        "SELECT key, value FROM settings
         WHERE key IN ('organization_name', 'inventory_format', 'inventory_number_length', 'public_base_url')",
    )
    .fetch_all(&state.pool)
    .await
    .map_err(ApiError::internal)?;
    let mut map = Map::new();
    for row in &rows {
        use sqlx::Row;
        let key: String = row.try_get("key").map_err(ApiError::internal)?;
        let value: Value = row.try_get("value").map_err(ApiError::internal)?;
        map.insert(key, value);
    }
    Ok(Json(json!({ "data": map })))
}

pub async fn update_settings(
    State(state): State<AppState>,
    user: CurrentUser,
    Json(payload): Json<Value>,
) -> Result<Json<Value>, ApiError> {
    user.require_admin()?;
    let object = payload
        .as_object()
        .ok_or_else(|| ApiError::validation("Settings payload must be an object"))?;

    let mut updates: Vec<(String, Value)> = Vec::new();
    for (key, value) in object {
        if !SETTING_KEYS.contains(&key.as_str()) || key == "public_base_url" {
            continue;
        }
        if is_secret(key) {
            let Some(text) = value.as_str() else {
                continue;
            };
            if text.trim().is_empty() {
                continue;
            }
            updates.push((key.clone(), Value::String(text.trim().to_string())));
            continue;
        }
        validate_setting(key, value).map_err(ApiError::validation)?;
        updates.push((key.clone(), value.clone()));
    }

    let old_settings = read_settings(&state).await?;
    let assets_count: i64 = sqlx::query_scalar("SELECT count(*) FROM assets")
        .fetch_one(&state.pool)
        .await
        .map_err(ApiError::internal)?;

    let mut tx = state.pool.begin().await.map_err(ApiError::internal)?;
    for (key, value) in &updates {
        sqlx::query(
            "INSERT INTO settings (key, value) VALUES ($1, $2)
             ON CONFLICT (key) DO UPDATE SET value = EXCLUDED.value",
        )
        .bind(key)
        .bind(value)
        .execute(&mut *tx)
        .await
        .map_err(ApiError::internal)?;
    }

    let inventory_changed = updates.iter().any(|(key, value)| {
        (key == "inventory_format" || key == "inventory_number_length")
            && old_settings.get(key) != Some(value)
    });
    if inventory_changed && assets_count > 0 {
        sqlx::query(
            "INSERT INTO events (id, entity_type, entity_id, event_type, actor_id, payload)
             VALUES ($1, 'settings', $2, 'inventory_format_changed', $3, $4)",
        )
        .bind(Uuid::now_v7())
        .bind(user.id)
        .bind(user.id)
        .bind(json!({
            "old_format": old_settings.get("inventory_format"),
            "old_length": old_settings.get("inventory_number_length"),
        }))
        .execute(&mut *tx)
        .await
        .map_err(ApiError::internal)?;
    }
    tx.commit().await.map_err(ApiError::internal)?;

    let map = read_settings(&state).await?;
    Ok(Json(json!({
        "data": map,
        "meta": { "inventory_format_changed_with_assets": inventory_changed && assets_count > 0 }
    })))
}
