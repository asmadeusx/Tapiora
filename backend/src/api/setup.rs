use axum::{Json, extract::State};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::{Postgres, Transaction};
use uuid::Uuid;

use super::{ApiError, AppState};
use crate::domain::password::{hash_password, validate_password};

pub async fn status(State(state): State<AppState>) -> Result<Json<Value>, ApiError> {
    let has_users: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM users)")
        .fetch_one(&state.pool)
        .await
        .map_err(ApiError::internal)?;

    Ok(Json(json!({ "needs_setup": !has_users })))
}

#[derive(Deserialize)]
pub struct SetupInit {
    admin: AdminInit,
    organization: OrganizationInit,
    inventory: InventoryInit,
    email: Option<EmailInit>,
    #[serde(default)]
    demo_data: bool,
}

#[derive(Deserialize)]
pub struct AdminInit {
    email: String,
    password: String,
    password_confirm: String,
    full_name: String,
}

#[derive(Deserialize)]
pub struct OrganizationInit {
    name: String,
}

#[derive(Deserialize)]
pub struct InventoryInit {
    format: String,
    number_length: i32,
}

#[derive(Deserialize)]
pub struct EmailInit {
    #[serde(default)]
    enabled: bool,
    smtp_host: Option<String>,
    smtp_port: Option<i32>,
    smtp_username: Option<String>,
    smtp_password: Option<String>,
    from_address: Option<String>,
    from_name: Option<String>,
}

async fn upsert_setting(
    tx: &mut Transaction<'_, Postgres>,
    key: &str,
    value: Value,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO settings (key, value) VALUES ($1, $2)
         ON CONFLICT (key) DO UPDATE SET value = EXCLUDED.value",
    )
    .bind(key)
    .bind(value)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub async fn init(
    State(state): State<AppState>,
    body: Result<Json<SetupInit>, axum::extract::rejection::JsonRejection>,
) -> Result<Json<Value>, ApiError> {
    let already_configured: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM users)")
        .fetch_one(&state.pool)
        .await
        .map_err(ApiError::internal)?;
    if already_configured {
        return Err(ApiError::conflict(
            "SETUP_ALREADY_COMPLETED",
            "Initial setup has already been completed",
        ));
    }

    let Json(req) = body.map_err(|rejection| ApiError::validation(rejection.body_text()))?;

    let email = req.admin.email.trim().to_lowercase();
    if email.is_empty() || email.len() > 254 || !email.contains('@') {
        return Err(ApiError::validation("Invalid admin email"));
    }
    if req.admin.password != req.admin.password_confirm {
        return Err(ApiError::bad_request(
            "PASSWORD_MISMATCH",
            "Password confirmation does not match",
        ));
    }
    validate_password(&req.admin.password)
        .map_err(|message| ApiError::bad_request("WEAK_PASSWORD", message))?;

    let org_name = req.organization.name.trim();
    if org_name.is_empty() {
        return Err(ApiError::validation("Organization name is required"));
    }

    if !matches!(
        req.inventory.format.as_str(),
        "with_org_code" | "without_org_code"
    ) {
        return Err(ApiError::validation(
            "Inventory format must be with_org_code or without_org_code",
        ));
    }
    if !(6..=32).contains(&req.inventory.number_length) {
        return Err(ApiError::validation(
            "Inventory number length must be at least 6",
        ));
    }

    if let Some(email_cfg) = &req.email
        && email_cfg.enabled
    {
        let host = email_cfg
            .smtp_host
            .as_deref()
            .map(str::trim)
            .filter(|v| !v.is_empty());
        let from = email_cfg
            .from_address
            .as_deref()
            .map(str::trim)
            .filter(|v| !v.is_empty());
        if host.is_none() {
            return Err(ApiError::validation(
                "SMTP host is required when email is enabled",
            ));
        }
        if from.is_none() {
            return Err(ApiError::validation(
                "From address is required when email is enabled",
            ));
        }
        let port = email_cfg.smtp_port.unwrap_or(587);
        if !(1..=65535).contains(&port) {
            return Err(ApiError::validation("Invalid SMTP port"));
        }
    }

    let full_name = req.admin.full_name.trim().to_string();
    let admin_hash = tokio::task::spawn_blocking(move || hash_password(&req.admin.password))
        .await
        .map_err(ApiError::internal)?
        .map_err(ApiError::internal)?;

    let mut tx = state.pool.begin().await.map_err(ApiError::internal)?;
    sqlx::query("SELECT pg_advisory_xact_lock(728119001)")
        .execute(&mut *tx)
        .await
        .map_err(ApiError::internal)?;

    let users_count: i64 = sqlx::query_scalar("SELECT count(*) FROM users")
        .fetch_one(&mut *tx)
        .await
        .map_err(ApiError::internal)?;
    if users_count > 0 {
        return Err(ApiError::conflict(
            "SETUP_ALREADY_COMPLETED",
            "Initial setup has already been completed",
        ));
    }

    let admin_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO users (id, email, password_hash, full_name, role)
         VALUES ($1, $2, $3, $4, 'admin')",
    )
    .bind(admin_id)
    .bind(&email)
    .bind(&admin_hash)
    .bind(if full_name.is_empty() {
        None
    } else {
        Some(full_name)
    })
    .execute(&mut *tx)
    .await
    .map_err(ApiError::internal)?;

    upsert_setting(&mut tx, "organization_name", json!(org_name))
        .await
        .map_err(ApiError::internal)?;
    upsert_setting(&mut tx, "inventory_format", json!(req.inventory.format))
        .await
        .map_err(ApiError::internal)?;
    upsert_setting(
        &mut tx,
        "inventory_number_length",
        json!(req.inventory.number_length),
    )
    .await
    .map_err(ApiError::internal)?;
    upsert_setting(&mut tx, "inventory_next_seq", json!(1))
        .await
        .map_err(ApiError::internal)?;
    upsert_setting(&mut tx, "short_code_next_seq", json!(1))
        .await
        .map_err(ApiError::internal)?;
    upsert_setting(
        &mut tx,
        "public_base_url",
        json!(state.config.public_base_url),
    )
    .await
    .map_err(ApiError::internal)?;
    upsert_setting(&mut tx, "warranty_notify_days", json!([30, 60, 90]))
        .await
        .map_err(ApiError::internal)?;
    upsert_setting(&mut tx, "password_policy_level", json!("top1000"))
        .await
        .map_err(ApiError::internal)?;
    upsert_setting(&mut tx, "password_min_length", json!(4))
        .await
        .map_err(ApiError::internal)?;
    upsert_setting(&mut tx, "password_history_count", json!(5))
        .await
        .map_err(ApiError::internal)?;
    upsert_setting(&mut tx, "password_expiry_days", json!(0))
        .await
        .map_err(ApiError::internal)?;

    let email_enabled = req.email.as_ref().map(|cfg| cfg.enabled).unwrap_or(false);
    let email_cfg = req.email.as_ref();
    upsert_setting(&mut tx, "email_enabled", json!(email_enabled))
        .await
        .map_err(ApiError::internal)?;
    upsert_setting(
        &mut tx,
        "email_smtp_host",
        json!(
            email_cfg
                .and_then(|c| c.smtp_host.as_deref())
                .map(str::trim)
                .filter(|v| !v.is_empty())
        ),
    )
    .await
    .map_err(ApiError::internal)?;
    upsert_setting(
        &mut tx,
        "email_smtp_port",
        json!(email_cfg.and_then(|c| c.smtp_port).unwrap_or(587)),
    )
    .await
    .map_err(ApiError::internal)?;
    upsert_setting(
        &mut tx,
        "email_smtp_username",
        json!(
            email_cfg
                .and_then(|c| c.smtp_username.as_deref())
                .map(str::trim)
                .filter(|v| !v.is_empty())
        ),
    )
    .await
    .map_err(ApiError::internal)?;
    upsert_setting(
        &mut tx,
        "email_smtp_password",
        json!(email_cfg.and_then(|c| c.smtp_password.as_deref())),
    )
    .await
    .map_err(ApiError::internal)?;
    upsert_setting(
        &mut tx,
        "email_from_address",
        json!(
            email_cfg
                .and_then(|c| c.from_address.as_deref())
                .map(str::trim)
                .filter(|v| !v.is_empty())
        ),
    )
    .await
    .map_err(ApiError::internal)?;
    upsert_setting(
        &mut tx,
        "email_from_name",
        json!(
            email_cfg
                .and_then(|c| c.from_name.as_deref())
                .map(str::trim)
                .filter(|v| !v.is_empty())
        ),
    )
    .await
    .map_err(ApiError::internal)?;

    if req.demo_data {
        crate::application::demo::seed_demo(&mut tx, admin_id)
            .await
            .map_err(ApiError::internal)?;
        upsert_setting(&mut tx, "short_code_next_seq", json!(10))
            .await
            .map_err(ApiError::internal)?;
        upsert_setting(&mut tx, "inventory_next_seq", json!(10))
            .await
            .map_err(ApiError::internal)?;
    }

    tx.commit().await.map_err(ApiError::internal)?;

    Ok(Json(json!({
        "data": {
            "admin_email": email,
            "demo_data": req.demo_data,
            "needs_setup": false
        }
    })))
}
