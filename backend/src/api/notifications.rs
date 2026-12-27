use axum::{Json, extract::State};
use serde_json::{Value, json};

use super::{ApiError, AppState, auth::CurrentUser};

pub async fn list_notifications(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<Json<Value>, ApiError> {
    if user.role == "employee" {
        return Ok(Json(json!({ "data": [] })));
    }

    let mut alerts: Vec<Value> = Vec::new();

    let warranty_rows = sqlx::query(
        "SELECT a.id, a.short_code, a.name, a.warranty_until
         FROM assets a
         WHERE a.status <> 'written_off' AND a.warranty_until IS NOT NULL
           AND a.warranty_until >= CURRENT_DATE
           AND a.warranty_until <= CURRENT_DATE + 30
         ORDER BY a.warranty_until ASC LIMIT 10",
    )
    .fetch_all(&state.pool)
    .await
    .map_err(ApiError::internal)?;
    for row in &warranty_rows {
        use sqlx::Row;
        let id: uuid::Uuid = row.try_get("id").map_err(ApiError::internal)?;
        let short_code: String = row.try_get("short_code").map_err(ApiError::internal)?;
        let name: String = row.try_get("name").map_err(ApiError::internal)?;
        let date: chrono::NaiveDate = row.try_get("warranty_until").map_err(ApiError::internal)?;
        alerts.push(json!({
            "key": format!("warranty:{id}"),
            "type": "warranty",
            "severity": "warning",
            "title": format!("{short_code} · {name}"),
            "subtitle": format!("Гарантия до {}", date.format("%d.%m.%Y")),
            "link": format!("/assets/{id}"),
        }));
    }

    let repair_rows = sqlx::query(
        "SELECT id, short_code, name FROM assets WHERE status = 'repair' ORDER BY updated_at DESC LIMIT 10",
    )
    .fetch_all(&state.pool)
    .await
    .map_err(ApiError::internal)?;
    for row in &repair_rows {
        use sqlx::Row;
        let id: uuid::Uuid = row.try_get("id").map_err(ApiError::internal)?;
        let short_code: String = row.try_get("short_code").map_err(ApiError::internal)?;
        let name: String = row.try_get("name").map_err(ApiError::internal)?;
        alerts.push(json!({
            "key": format!("repair:{id}"),
            "type": "repair",
            "severity": "info",
            "title": format!("{short_code} · {name}"),
            "subtitle": "Актив в ремонте",
            "link": format!("/assets/{id}"),
        }));
    }

    let license_rows = sqlx::query(
        "SELECT id, name, expires_at FROM licenses
         WHERE is_active = true AND expires_at IS NOT NULL
           AND expires_at >= CURRENT_DATE AND expires_at <= CURRENT_DATE + 30
         ORDER BY expires_at ASC LIMIT 10",
    )
    .fetch_all(&state.pool)
    .await
    .map_err(ApiError::internal)?;
    for row in &license_rows {
        use sqlx::Row;
        let id: uuid::Uuid = row.try_get("id").map_err(ApiError::internal)?;
        let name: String = row.try_get("name").map_err(ApiError::internal)?;
        let date: chrono::NaiveDate = row.try_get("expires_at").map_err(ApiError::internal)?;
        alerts.push(json!({
            "key": format!("license:{id}"),
            "type": "license",
            "severity": "warning",
            "title": name,
            "subtitle": format!("Лицензия истекает {}", date.format("%d.%m.%Y")),
            "link": "/licenses",
        }));
    }

    if user.role == "admin" {
        let backup = super::system::backup_health(&state).await;
        let stale = backup
            .get("is_stale")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let drill_stale = backup
            .get("drill_stale")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let error = backup
            .get("last_error")
            .and_then(Value::as_str)
            .map(ToString::to_string);
        if stale || drill_stale || error.is_some() {
            let subtitle = if let Some(err) = error {
                format!("Ошибка backup: {err}")
            } else if stale {
                "Нет свежего успешного backup".to_string()
            } else {
                "Давно не выполнялся restore-drill".to_string()
            };
            alerts.push(json!({
                "key": "backup:status",
                "type": "backup",
                "severity": "warning",
                "title": "Резервное копирование",
                "subtitle": subtitle,
                "link": "/admin/health",
            }));
        }
    }

    Ok(Json(json!({ "data": alerts })))
}
