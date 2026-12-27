use axum::{
    Json,
    extract::{Query, State},
};
use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::{Row, postgres::PgRow};
use uuid::Uuid;

use super::{ApiError, AppState, auth::CurrentUser};

#[derive(Deserialize)]
pub struct AuditQuery {
    page: Option<i64>,
    per_page: Option<i64>,
    entity_type: Option<String>,
    event_type: Option<String>,
    actor_id: Option<Uuid>,
    q: Option<String>,
    date_from: Option<String>,
    date_to: Option<String>,
}

pub async fn list_audit(
    State(state): State<AppState>,
    user: CurrentUser,
    Query(params): Query<AuditQuery>,
) -> Result<Json<Value>, ApiError> {
    user.require_admin()?;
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
    let entity_type = params
        .entity_type
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let event_type = params
        .event_type
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let date_from = params
        .date_from
        .as_deref()
        .filter(|value| !value.is_empty())
        .and_then(|value| chrono::NaiveDate::parse_from_str(value, "%Y-%m-%d").ok())
        .map(|date| date.and_hms_opt(0, 0, 0).unwrap());
    let date_to = params
        .date_to
        .as_deref()
        .filter(|value| !value.is_empty())
        .and_then(|value| chrono::NaiveDate::parse_from_str(value, "%Y-%m-%d").ok())
        .map(|date| {
            (date + chrono::Duration::days(1))
                .and_hms_opt(0, 0, 0)
                .unwrap()
        });

    let filter = "WHERE ($1::text IS NULL OR e.entity_type = $1)
        AND ($2::text IS NULL OR e.event_type = $2)
        AND ($3::uuid IS NULL OR e.actor_id = $3)
        AND ($4::text IS NULL OR COALESCE(u.email, '') ILIKE $4 OR COALESCE(u.full_name, '') ILIKE $4)
        AND ($5::timestamp IS NULL OR e.created_at >= $5)
        AND ($6::timestamp IS NULL OR e.created_at < $6)";

    let count_sql =
        format!("SELECT count(*) FROM events e LEFT JOIN users u ON u.id = e.actor_id {filter}");
    let total: i64 = sqlx::query_scalar(&count_sql)
        .bind(entity_type)
        .bind(event_type)
        .bind(params.actor_id)
        .bind(&pattern)
        .bind(date_from)
        .bind(date_to)
        .fetch_one(&state.pool)
        .await
        .map_err(ApiError::internal)?;

    let sql = format!(
        "SELECT e.id, e.entity_type, e.entity_id, e.event_type, e.actor_id,
                COALESCE(u.full_name, u.email) AS actor_name, e.payload, e.created_at
         FROM events e
         LEFT JOIN users u ON u.id = e.actor_id
         {filter}
         ORDER BY e.created_at DESC, e.id DESC
         LIMIT $7 OFFSET $8"
    );
    let offset = (page - 1) * per_page;
    let rows = sqlx::query(&sql)
        .bind(entity_type)
        .bind(event_type)
        .bind(params.actor_id)
        .bind(&pattern)
        .bind(date_from)
        .bind(date_to)
        .bind(per_page)
        .bind(offset)
        .fetch_all(&state.pool)
        .await
        .map_err(ApiError::internal)?;

    let mut data = Vec::with_capacity(rows.len());
    for row in &rows {
        data.push(event_json(row).map_err(ApiError::internal)?);
    }
    Ok(Json(json!({
        "data": data,
        "meta": { "page": page, "per_page": per_page, "total": total }
    })))
}

fn event_json(row: &PgRow) -> Result<Value, sqlx::Error> {
    Ok(json!({
        "id": row.try_get::<Uuid, _>("id")?,
        "entity_type": row.try_get::<String, _>("entity_type")?,
        "entity_id": row.try_get::<Uuid, _>("entity_id")?,
        "event_type": row.try_get::<String, _>("event_type")?,
        "actor_id": row.try_get::<Option<Uuid>, _>("actor_id")?,
        "actor_name": row.try_get::<Option<String>, _>("actor_name")?,
        "payload": row.try_get::<Value, _>("payload")?,
        "created_at": row.try_get::<DateTime<Utc>, _>("created_at")?,
    }))
}
