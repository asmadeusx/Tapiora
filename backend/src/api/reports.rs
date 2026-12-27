use axum::{
    Json,
    body::Body,
    extract::{Query, State},
    http::{Response, header},
};
use chrono::NaiveDate;
use rust_xlsxwriter::Workbook;
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::{Row, postgres::PgRow};
use uuid::Uuid;

use super::{ApiError, AppState, auth::CurrentUser};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ReportKind {
    WhatWho,
    WhatDepartments,
    Warranty,
}

#[derive(Deserialize)]
pub struct ReportParams {
    q: Option<String>,
    location_id: Option<Uuid>,
    employee_id: Option<Uuid>,
    department_id: Option<Uuid>,
    days: Option<i32>,
}

#[derive(Deserialize)]
pub struct ExportParams {
    report: String,
    q: Option<String>,
    location_id: Option<Uuid>,
    employee_id: Option<Uuid>,
    department_id: Option<Uuid>,
    days: Option<i32>,
    short_code: Option<String>,
}

fn pattern_from(q: &Option<String>) -> Option<String> {
    q.as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| format!("%{value}%"))
}

fn report_columns(kind: ReportKind) -> Vec<(&'static str, &'static str)> {
    match kind {
        ReportKind::WhatWho => vec![
            ("employee_name", "Сотрудник"),
            ("employee_position", "Должность"),
            ("short_code", "Код"),
            ("inventory_number", "Инвентарный номер"),
            ("name", "Название"),
            ("type", "Тип"),
            ("status", "Статус"),
            ("location_name", "Локация"),
            ("serial_number", "Серийный номер"),
            ("notes", "Заметки"),
        ],
        ReportKind::WhatDepartments => vec![
            ("department_name", "Отдел"),
            ("short_code", "Код"),
            ("inventory_number", "Инвентарный номер"),
            ("name", "Название"),
            ("type", "Тип"),
            ("status", "Статус"),
            ("location_name", "Локация"),
            ("employee_name", "Сотрудник"),
            ("serial_number", "Серийный номер"),
            ("notes", "Заметки"),
        ],
        ReportKind::Warranty => vec![
            ("short_code", "Код"),
            ("inventory_number", "Инвентарный номер"),
            ("name", "Название"),
            ("type", "Тип"),
            ("status", "Статус"),
            ("location_name", "Локация"),
            ("employee_name", "Сотрудник"),
            ("department_name", "Отдел"),
            ("warranty_until", "Гарантия до"),
            ("notes", "Заметки"),
        ],
    }
}

fn row_to_json(row: &PgRow, kind: ReportKind) -> Result<Value, sqlx::Error> {
    Ok(match kind {
        ReportKind::WhatWho => json!({
            "employee_name": row.try_get::<String, _>("employee_name")?,
            "employee_position": row.try_get::<Option<String>, _>("employee_position")?,
            "short_code": row.try_get::<String, _>("short_code")?,
            "inventory_number": row.try_get::<Option<String>, _>("inventory_number")?,
            "name": row.try_get::<String, _>("name")?,
            "type": row.try_get::<String, _>("type")?,
            "status": row.try_get::<String, _>("status")?,
            "location_name": row.try_get::<String, _>("location_name")?,
            "serial_number": row.try_get::<Option<String>, _>("serial_number")?,
            "notes": row.try_get::<Option<String>, _>("notes")?,
        }),
        ReportKind::WhatDepartments => json!({
            "department_name": row.try_get::<String, _>("department_name")?,
            "short_code": row.try_get::<String, _>("short_code")?,
            "inventory_number": row.try_get::<Option<String>, _>("inventory_number")?,
            "name": row.try_get::<String, _>("name")?,
            "type": row.try_get::<String, _>("type")?,
            "status": row.try_get::<String, _>("status")?,
            "location_name": row.try_get::<String, _>("location_name")?,
            "employee_name": row.try_get::<Option<String>, _>("employee_name")?,
            "serial_number": row.try_get::<Option<String>, _>("serial_number")?,
            "notes": row.try_get::<Option<String>, _>("notes")?,
        }),
        ReportKind::Warranty => json!({
            "short_code": row.try_get::<String, _>("short_code")?,
            "inventory_number": row.try_get::<Option<String>, _>("inventory_number")?,
            "name": row.try_get::<String, _>("name")?,
            "type": row.try_get::<String, _>("type")?,
            "status": row.try_get::<String, _>("status")?,
            "location_name": row.try_get::<String, _>("location_name")?,
            "employee_name": row.try_get::<Option<String>, _>("employee_name")?,
            "department_name": row.try_get::<Option<String>, _>("department_name")?,
            "warranty_until": row.try_get::<Option<NaiveDate>, _>("warranty_until")?,
            "notes": row.try_get::<Option<String>, _>("notes")?,
        }),
    })
}

async fn fetch_rows(
    state: &AppState,
    kind: ReportKind,
    params: &ReportParams,
) -> Result<Vec<Value>, ApiError> {
    let pattern = pattern_from(&params.q);
    let rows = match kind {
        ReportKind::WhatWho => {
            sqlx::query(
                "SELECT e.full_name AS employee_name, e.position AS employee_position,
                        a.short_code, a.inventory_number, a.name, a.type, a.status,
                        l.name AS location_name, a.serial_number, a.notes
                 FROM assets a
                 JOIN locations l ON l.id = a.location_id
                 JOIN employees e ON (
                    a.employee_id = e.id
                    OR (a.employee_id IS NULL AND a.department_id IS NULL
                        AND l.attrs->>'employee_id' = e.id::text)
                 )
                 WHERE ($1::text IS NULL
                        OR a.short_code ILIKE $1
                        OR COALESCE(a.inventory_number, '') ILIKE $1
                        OR a.name ILIKE $1
                        OR COALESCE(a.serial_number, '') ILIKE $1
                        OR e.full_name ILIKE $1)
                   AND ($2::uuid IS NULL OR a.location_id IN (
                        WITH RECURSIVE descendants AS (
                            SELECT id FROM locations WHERE id = $2
                            UNION ALL
                            SELECT l2.id FROM locations l2 JOIN descendants ds ON l2.parent_id = ds.id
                        )
                        SELECT id FROM descendants
                   ))
                   AND ($3::uuid IS NULL OR e.id = $3)
                   AND ($4::uuid IS NULL OR e.department_id = $4)
                 ORDER BY e.full_name ASC, a.short_code ASC",
            )
            .bind(&pattern)
            .bind(params.location_id)
            .bind(params.employee_id)
            .bind(params.department_id)
            .fetch_all(&state.pool)
            .await
            .map_err(ApiError::internal)?
        }
        ReportKind::WhatDepartments => {
            sqlx::query(
                "SELECT d.name AS department_name, a.short_code, a.inventory_number, a.name,
                        a.type, a.status, l.name AS location_name,
                        e.full_name AS employee_name, a.serial_number, a.notes
                 FROM assets a
                 JOIN locations l ON l.id = a.location_id
                 JOIN locations d ON d.id = a.department_id AND d.type = 'department'
                 LEFT JOIN employees e ON e.id = a.employee_id
                 WHERE ($1::text IS NULL
                        OR a.short_code ILIKE $1
                        OR COALESCE(a.inventory_number, '') ILIKE $1
                        OR a.name ILIKE $1
                        OR COALESCE(a.serial_number, '') ILIKE $1
                        OR d.name ILIKE $1)
                   AND ($2::uuid IS NULL OR a.location_id IN (
                        WITH RECURSIVE descendants AS (
                            SELECT id FROM locations WHERE id = $2
                            UNION ALL
                            SELECT l2.id FROM locations l2 JOIN descendants ds ON l2.parent_id = ds.id
                        )
                        SELECT id FROM descendants
                   ))
                   AND ($3::uuid IS NULL OR a.department_id = $3)
                 ORDER BY d.name ASC, a.short_code ASC",
            )
            .bind(&pattern)
            .bind(params.location_id)
            .bind(params.department_id)
            .fetch_all(&state.pool)
            .await
            .map_err(ApiError::internal)?
        }
        ReportKind::Warranty => {
            let days = params.days.unwrap_or(30).clamp(1, 3650);
            sqlx::query(
                "SELECT a.short_code, a.inventory_number, a.name, a.type, a.status,
                        l.name AS location_name, e.full_name AS employee_name,
                        d.name AS department_name, a.warranty_until, a.notes
                 FROM assets a
                 JOIN locations l ON l.id = a.location_id
                 LEFT JOIN employees e ON e.id = a.employee_id
                 LEFT JOIN locations d ON d.id = a.department_id
                 WHERE a.warranty_until IS NOT NULL
                   AND a.warranty_until >= CURRENT_DATE
                   AND a.warranty_until <= CURRENT_DATE + $3
                   AND ($1::text IS NULL
                        OR a.short_code ILIKE $1
                        OR COALESCE(a.inventory_number, '') ILIKE $1
                        OR a.name ILIKE $1
                        OR COALESCE(a.serial_number, '') ILIKE $1)
                   AND ($2::uuid IS NULL OR a.location_id IN (
                        WITH RECURSIVE descendants AS (
                            SELECT id FROM locations WHERE id = $2
                            UNION ALL
                            SELECT l2.id FROM locations l2 JOIN descendants ds ON l2.parent_id = ds.id
                        )
                        SELECT id FROM descendants
                   ))
                 ORDER BY a.warranty_until ASC, a.short_code ASC",
            )
            .bind(&pattern)
            .bind(params.location_id)
            .bind(days)
            .fetch_all(&state.pool)
            .await
            .map_err(ApiError::internal)?
        }
    };

    let mut data = Vec::with_capacity(rows.len());
    for row in &rows {
        data.push(row_to_json(row, kind).map_err(ApiError::internal)?);
    }
    Ok(data)
}

fn ensure_report_access(user: &CurrentUser) -> Result<(), ApiError> {
    if user.role == "employee" {
        return Err(ApiError::forbidden());
    }
    Ok(())
}

pub async fn what_who(
    State(state): State<AppState>,
    user: CurrentUser,
    Query(params): Query<ReportParams>,
) -> Result<Json<Value>, ApiError> {
    ensure_report_access(&user)?;
    let rows = fetch_rows(&state, ReportKind::WhatWho, &params).await?;
    let total = rows.len();
    Ok(Json(json!({ "data": rows, "meta": { "total": total } })))
}

pub async fn what_departments(
    State(state): State<AppState>,
    user: CurrentUser,
    Query(params): Query<ReportParams>,
) -> Result<Json<Value>, ApiError> {
    ensure_report_access(&user)?;
    let rows = fetch_rows(&state, ReportKind::WhatDepartments, &params).await?;
    let total = rows.len();
    Ok(Json(json!({ "data": rows, "meta": { "total": total } })))
}

pub async fn warranty(
    State(state): State<AppState>,
    user: CurrentUser,
    Query(params): Query<ReportParams>,
) -> Result<Json<Value>, ApiError> {
    ensure_report_access(&user)?;
    let rows = fetch_rows(&state, ReportKind::Warranty, &params).await?;
    let total = rows.len();
    Ok(Json(json!({ "data": rows, "meta": { "total": total } })))
}

fn cell_text(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

pub async fn export_xlsx(
    State(state): State<AppState>,
    user: CurrentUser,
    Query(params): Query<ExportParams>,
) -> Result<Response<Body>, ApiError> {
    ensure_report_access(&user)?;
    let kind = match params.report.as_str() {
        "what-who" => ReportKind::WhatWho,
        "what-departments" => ReportKind::WhatDepartments,
        "warranty" => ReportKind::Warranty,
        _ => {
            return Err(ApiError::validation(
                "report must be what-who, what-departments or warranty",
            ));
        }
    };
    let report_params = ReportParams {
        q: params.q,
        location_id: params.location_id,
        employee_id: params.employee_id,
        department_id: params.department_id,
        days: params.days,
    };
    let mut rows = fetch_rows(&state, kind, &report_params).await?;
    if let Some(selected) = params.short_code.as_deref() {
        let selected: std::collections::HashSet<&str> = selected
            .split(',')
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .collect();
        if !selected.is_empty() {
            rows.retain(|row| {
                row.get("short_code")
                    .and_then(Value::as_str)
                    .is_some_and(|code| selected.contains(code))
            });
        }
    }
    let columns = report_columns(kind);

    let mut workbook = Workbook::new();
    let sheet = workbook.add_worksheet();
    sheet
        .set_name("Report")
        .map_err(|err| ApiError::internal(err.to_string()))?;
    for (col, (_, title)) in columns.iter().enumerate() {
        sheet
            .write_string(0, col as u16, *title)
            .map_err(|err| ApiError::internal(err.to_string()))?;
    }
    for (row_idx, row) in rows.iter().enumerate() {
        for (col, (key, _)) in columns.iter().enumerate() {
            let text = row.get(*key).map(cell_text).unwrap_or_default();
            sheet
                .write_string((row_idx + 1) as u32, col as u16, &text)
                .map_err(|err| ApiError::internal(err.to_string()))?;
        }
    }
    let bytes = workbook
        .save_to_buffer()
        .map_err(|err| ApiError::internal(err.to_string()))?;

    Response::builder()
        .status(200)
        .header(
            header::CONTENT_TYPE,
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        )
        .header(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{}.xlsx\"", params.report),
        )
        .body(Body::from(bytes))
        .map_err(ApiError::internal)
}

pub async fn export_csv(
    State(state): State<AppState>,
    user: CurrentUser,
    Query(params): Query<ExportParams>,
) -> Result<Response<Body>, ApiError> {
    ensure_report_access(&user)?;
    let kind = match params.report.as_str() {
        "what-who" => ReportKind::WhatWho,
        "what-departments" => ReportKind::WhatDepartments,
        "warranty" => ReportKind::Warranty,
        _ => {
            return Err(ApiError::validation(
                "report must be what-who, what-departments or warranty",
            ));
        }
    };
    let report_params = ReportParams {
        q: params.q,
        location_id: params.location_id,
        employee_id: params.employee_id,
        department_id: params.department_id,
        days: params.days,
    };
    let rows = fetch_rows(&state, kind, &report_params).await?;
    let columns = report_columns(kind);
    let mut writer = csv::Writer::from_writer(Vec::new());
    writer
        .write_record(columns.iter().map(|(_, title)| *title))
        .map_err(ApiError::internal)?;
    for row in &rows {
        let record: Vec<String> = columns
            .iter()
            .map(|(key, _)| row.get(*key).map(cell_text).unwrap_or_default())
            .collect();
        writer.write_record(record).map_err(ApiError::internal)?;
    }
    let bytes = writer
        .into_inner()
        .map_err(|err| ApiError::internal(err.to_string()))?;

    Response::builder()
        .status(200)
        .header(header::CONTENT_TYPE, "text/csv; charset=utf-8")
        .header(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{}.csv\"", params.report),
        )
        .body(Body::from(bytes))
        .map_err(ApiError::internal)
}
