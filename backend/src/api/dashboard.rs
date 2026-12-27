use std::collections::HashMap;

use axum::{Json, extract::State};
use chrono::{DateTime, NaiveDate, Utc};
use serde_json::{Value, json};
use sqlx::{Row, postgres::PgRow};
use uuid::Uuid;

use super::{ApiError, AppState, auth::CurrentUser};

const UNASSIGNED_CONDITION: &str = "a.employee_id IS NULL AND a.department_id IS NULL AND COALESCE(l.attrs->>'employee_id', '') = ''";

fn brief_json(row: &PgRow) -> Result<Value, sqlx::Error> {
    Ok(json!({
        "id": row.try_get::<Uuid, _>("id")?,
        "short_code": row.try_get::<String, _>("short_code")?,
        "name": row.try_get::<String, _>("name")?,
        "status": row.try_get::<String, _>("status")?,
        "location_name": row.try_get::<String, _>("location_name")?,
        "employee_name": row.try_get::<Option<String>, _>("employee_name")?,
        "department_name": row.try_get::<Option<String>, _>("department_name")?,
        "warranty_until": row.try_get::<Option<NaiveDate>, _>("warranty_until")?,
    }))
}

async fn fetch_briefs(
    state: &AppState,
    where_sql: &str,
    order_sql: &str,
) -> Result<Vec<Value>, ApiError> {
    let sql = format!(
        "SELECT a.id, a.short_code, a.name, a.status, l.name AS location_name,
                e.full_name AS employee_name, d.name AS department_name, a.warranty_until
         FROM assets a
         JOIN locations l ON l.id = a.location_id
         LEFT JOIN employees e ON e.id = a.employee_id
         LEFT JOIN locations d ON d.id = a.department_id
         WHERE {where_sql}
         ORDER BY {order_sql}
         LIMIT 10"
    );
    let rows = sqlx::query(&sql)
        .fetch_all(&state.pool)
        .await
        .map_err(ApiError::internal)?;
    let mut out = Vec::with_capacity(rows.len());
    for row in &rows {
        out.push(brief_json(row).map_err(ApiError::internal)?);
    }
    Ok(out)
}

fn collect_subtree(
    id: Uuid,
    nodes: &HashMap<Uuid, Value>,
    children: &HashMap<Uuid, Vec<Uuid>>,
    direct_counts: &HashMap<Uuid, i64>,
) -> (Value, i64) {
    let mut total = direct_counts.get(&id).copied().unwrap_or(0);
    let child_ids = children.get(&id).cloned().unwrap_or_default();
    let mut children_values = Vec::with_capacity(child_ids.len());
    for child_id in child_ids {
        let (child_value, child_total) = collect_subtree(child_id, nodes, children, direct_counts);
        total += child_total;
        children_values.push(child_value);
    }
    let mut node = nodes.get(&id).cloned().unwrap_or(Value::Null);
    if let Some(object) = node.as_object_mut() {
        object.insert("asset_count".to_string(), json!(total));
        object.insert("children".to_string(), Value::Array(children_values));
    }
    (node, total)
}

pub async fn dashboard(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<Json<Value>, ApiError> {
    if user.role == "employee" {
        return Err(ApiError::forbidden());
    }
    let summary_row = sqlx::query(
        "SELECT
            count(*)::bigint AS total_assets,
            count(*) FILTER (WHERE a.status = 'in_use')::bigint AS in_use,
            count(*) FILTER (WHERE a.status = 'storage')::bigint AS storage,
            count(*) FILTER (WHERE a.status = 'repair')::bigint AS repair,
            count(*) FILTER (WHERE a.status = 'written_off')::bigint AS written_off,
            count(*) FILTER (WHERE a.employee_id IS NULL AND a.department_id IS NULL
                AND COALESCE(l.attrs->>'employee_id', '') = '')::bigint AS unassigned,
            count(*) FILTER (WHERE a.warranty_until IS NOT NULL
                AND a.warranty_until >= CURRENT_DATE
                AND a.warranty_until <= CURRENT_DATE + 30)::bigint AS warranty_30,
            count(*) FILTER (WHERE a.warranty_until IS NOT NULL
                AND a.warranty_until >= CURRENT_DATE
                AND a.warranty_until <= CURRENT_DATE + 60)::bigint AS warranty_60,
            count(*) FILTER (WHERE a.warranty_until IS NOT NULL
                AND a.warranty_until >= CURRENT_DATE
                AND a.warranty_until <= CURRENT_DATE + 90)::bigint AS warranty_90
         FROM assets a
         JOIN locations l ON l.id = a.location_id",
    )
    .fetch_one(&state.pool)
    .await
    .map_err(ApiError::internal)?;

    let employees: i64 =
        sqlx::query_scalar("SELECT count(*) FROM employees WHERE is_active = true")
            .fetch_one(&state.pool)
            .await
            .map_err(ApiError::internal)?;
    let locations: i64 =
        sqlx::query_scalar("SELECT count(*) FROM locations WHERE is_active = true")
            .fetch_one(&state.pool)
            .await
            .map_err(ApiError::internal)?;
    let licenses: i64 = sqlx::query_scalar("SELECT count(*) FROM licenses WHERE is_active = true")
        .fetch_one(&state.pool)
        .await
        .map_err(ApiError::internal)?;
    let licenses_expiring_30: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM licenses WHERE is_active = true
         AND expires_at BETWEEN CURRENT_DATE AND CURRENT_DATE + 30",
    )
    .fetch_one(&state.pool)
    .await
    .map_err(ApiError::internal)?;

    let type_rows = sqlx::query(
        "SELECT type, count(*)::bigint AS cnt FROM assets GROUP BY type ORDER BY cnt DESC, type ASC",
    )
    .fetch_all(&state.pool)
    .await
    .map_err(ApiError::internal)?;
    let mut by_type = Vec::with_capacity(type_rows.len());
    for row in &type_rows {
        by_type.push(json!({
            "type": row.try_get::<String, _>("type").map_err(ApiError::internal)?,
            "count": row.try_get::<i64, _>("cnt").map_err(ApiError::internal)?,
        }));
    }

    let summary = json!({
        "total_assets": summary_row.try_get::<i64, _>("total_assets").map_err(ApiError::internal)?,
        "in_use": summary_row.try_get::<i64, _>("in_use").map_err(ApiError::internal)?,
        "storage": summary_row.try_get::<i64, _>("storage").map_err(ApiError::internal)?,
        "repair": summary_row.try_get::<i64, _>("repair").map_err(ApiError::internal)?,
        "written_off": summary_row.try_get::<i64, _>("written_off").map_err(ApiError::internal)?,
        "unassigned": summary_row.try_get::<i64, _>("unassigned").map_err(ApiError::internal)?,
        "warranty_30": summary_row.try_get::<i64, _>("warranty_30").map_err(ApiError::internal)?,
        "warranty_60": summary_row.try_get::<i64, _>("warranty_60").map_err(ApiError::internal)?,
        "warranty_90": summary_row.try_get::<i64, _>("warranty_90").map_err(ApiError::internal)?,
        "employees": employees,
        "locations": locations,
        "licenses": licenses,
        "licenses_expiring_30": licenses_expiring_30,
    });

    let location_rows = sqlx::query(
        "SELECT id, parent_id, type, name, code, is_active
         FROM locations WHERE is_active = true
         ORDER BY lower(name) ASC, created_at ASC",
    )
    .fetch_all(&state.pool)
    .await
    .map_err(ApiError::internal)?;

    let count_rows =
        sqlx::query("SELECT location_id, count(*)::bigint AS cnt FROM assets GROUP BY location_id")
            .fetch_all(&state.pool)
            .await
            .map_err(ApiError::internal)?;

    let mut direct_counts: HashMap<Uuid, i64> = HashMap::new();
    for row in &count_rows {
        let location_id: Uuid = row.try_get("location_id").map_err(ApiError::internal)?;
        let cnt: i64 = row.try_get("cnt").map_err(ApiError::internal)?;
        direct_counts.insert(location_id, cnt);
    }

    let mut nodes: HashMap<Uuid, Value> = HashMap::new();
    let mut parent_map: HashMap<Uuid, Option<Uuid>> = HashMap::new();
    let mut order: Vec<Uuid> = Vec::with_capacity(location_rows.len());
    for row in &location_rows {
        let id: Uuid = row.try_get("id").map_err(ApiError::internal)?;
        let parent_id: Option<Uuid> = row.try_get("parent_id").map_err(ApiError::internal)?;
        nodes.insert(
            id,
            json!({
                "id": id,
                "parent_id": parent_id,
                "type": row.try_get::<String, _>("type").map_err(ApiError::internal)?,
                "name": row.try_get::<String, _>("name").map_err(ApiError::internal)?,
                "code": row.try_get::<Option<String>, _>("code").map_err(ApiError::internal)?,
                "is_active": row.try_get::<bool, _>("is_active").map_err(ApiError::internal)?,
            }),
        );
        parent_map.insert(id, parent_id);
        order.push(id);
    }
    let mut children: HashMap<Uuid, Vec<Uuid>> = HashMap::new();
    let mut roots: Vec<Uuid> = Vec::new();
    for id in &order {
        match parent_map.get(id).copied().flatten() {
            Some(parent_id) if nodes.contains_key(&parent_id) => {
                children.entry(parent_id).or_default().push(*id);
            }
            _ => roots.push(*id),
        }
    }
    let location_tree: Vec<Value> = roots
        .into_iter()
        .map(|id| collect_subtree(id, &nodes, &children, &direct_counts).0)
        .collect();

    let event_rows = sqlx::query(
        "SELECT e.id, e.entity_id AS asset_id, a.short_code, a.name AS asset_name,
                e.event_type, COALESCE(u.full_name, u.email) AS actor_name,
                e.payload, e.created_at
         FROM events e
         JOIN assets a ON a.id = e.entity_id
         LEFT JOIN users u ON u.id = e.actor_id
         WHERE e.entity_type = 'asset'
         ORDER BY e.created_at DESC, e.id DESC
         LIMIT 15",
    )
    .fetch_all(&state.pool)
    .await
    .map_err(ApiError::internal)?;
    let mut recent_events = Vec::with_capacity(event_rows.len());
    for row in &event_rows {
        recent_events.push(json!({
            "id": row.try_get::<Uuid, _>("id").map_err(ApiError::internal)?,
            "asset_id": row.try_get::<Uuid, _>("asset_id").map_err(ApiError::internal)?,
            "asset_short_code": row.try_get::<String, _>("short_code").map_err(ApiError::internal)?,
            "asset_name": row.try_get::<String, _>("asset_name").map_err(ApiError::internal)?,
            "event_type": row.try_get::<String, _>("event_type").map_err(ApiError::internal)?,
            "actor_name": row.try_get::<Option<String>, _>("actor_name").map_err(ApiError::internal)?,
            "payload": row.try_get::<Value, _>("payload").map_err(ApiError::internal)?,
            "created_at": row.try_get::<DateTime<Utc>, _>("created_at").map_err(ApiError::internal)?,
        }));
    }

    let cost_rows = sqlx::query(
        "SELECT cost_currency, COALESCE(sum(cost), 0)::float8 AS total, count(cost)::bigint AS cnt
         FROM assets WHERE cost IS NOT NULL
         GROUP BY cost_currency ORDER BY total DESC, cost_currency ASC",
    )
    .fetch_all(&state.pool)
    .await
    .map_err(ApiError::internal)?;
    let mut costs_by_currency = Vec::with_capacity(cost_rows.len());
    for row in &cost_rows {
        costs_by_currency.push(json!({
            "currency": row.try_get::<String, _>("cost_currency").map_err(ApiError::internal)?,
            "total": row.try_get::<f64, _>("total").map_err(ApiError::internal)?,
            "count": row.try_get::<i64, _>("cnt").map_err(ApiError::internal)?,
        }));
    }

    let department_rows = sqlx::query(
        "SELECT d.name AS department_name, count(*)::bigint AS cnt
         FROM assets a
         JOIN locations d ON d.id = a.department_id AND d.type = 'department'
         GROUP BY d.name ORDER BY cnt DESC, d.name ASC LIMIT 8",
    )
    .fetch_all(&state.pool)
    .await
    .map_err(ApiError::internal)?;
    let mut top_departments = Vec::with_capacity(department_rows.len());
    for row in &department_rows {
        top_departments.push(json!({
            "department_name": row.try_get::<String, _>("department_name").map_err(ApiError::internal)?,
            "count": row.try_get::<i64, _>("cnt").map_err(ApiError::internal)?,
        }));
    }

    let warranty_rows = sqlx::query(
        "SELECT to_char(month, 'YYYY-MM') AS month,
                (SELECT count(*) FROM assets a
                 WHERE a.warranty_until >= month::date
                   AND a.warranty_until < (month + interval '1 month')::date)::bigint AS cnt
         FROM generate_series(date_trunc('month', CURRENT_DATE),
                              date_trunc('month', CURRENT_DATE) + interval '5 months',
                              interval '1 month') AS month
         ORDER BY month ASC",
    )
    .fetch_all(&state.pool)
    .await
    .map_err(ApiError::internal)?;
    let mut warranty_by_month = Vec::with_capacity(warranty_rows.len());
    for row in &warranty_rows {
        warranty_by_month.push(json!({
            "month": row.try_get::<String, _>("month").map_err(ApiError::internal)?,
            "count": row.try_get::<i64, _>("cnt").map_err(ApiError::internal)?,
        }));
    }

    let repair = fetch_briefs(&state, "a.status = 'repair'", "a.updated_at DESC").await?;
    let unassigned = fetch_briefs(&state, UNASSIGNED_CONDITION, "a.updated_at DESC").await?;
    let warranty = fetch_briefs(
        &state,
        "a.warranty_until IS NOT NULL AND a.warranty_until >= CURRENT_DATE AND a.warranty_until <= CURRENT_DATE + 90",
        "a.warranty_until ASC",
    )
    .await?;

    Ok(Json(json!({
        "data": {
            "summary": summary,
            "by_type": by_type,
            "costs_by_currency": costs_by_currency,
            "top_departments": top_departments,
            "warranty_by_month": warranty_by_month,
            "location_tree": location_tree,
            "recent_events": recent_events,
            "attention": {
                "repair": repair,
                "unassigned": unassigned,
                "warranty": warranty,
            }
        }
    })))
}
