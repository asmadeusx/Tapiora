use std::collections::{HashMap, HashSet};

use axum::{
    Json,
    extract::{Query, State},
};
use chrono::NaiveDate;
use csv::StringRecord;
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::{Postgres, Transaction};
use uuid::Uuid;

use super::{
    ApiError, AppState,
    assets::{
        generate_inventory_number, generate_short_code, normalize_inventory, validate_asset_status,
        validate_asset_type,
    },
    auth::CurrentUser,
    locations::{validate_legal_entity_rule, validate_location_type},
};

#[derive(Deserialize)]
pub struct ImportQuery {
    dry_run: Option<bool>,
}

fn headers_map(headers: &StringRecord) -> HashMap<String, usize> {
    let mut map = HashMap::new();
    for (idx, name) in headers.iter().enumerate() {
        let normalized = name.trim().to_lowercase().replace(' ', "_");
        map.insert(normalized, idx);
    }
    map
}

fn get_field(record: &StringRecord, headers: &HashMap<String, usize>, key: &str) -> Option<String> {
    let idx = *headers.get(key)?;
    record
        .get(idx)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToString::to_string)
}

fn parse_date_value(value: Option<String>, field: &str) -> Result<Option<NaiveDate>, String> {
    let Some(value) = value else {
        return Ok(None);
    };
    NaiveDate::parse_from_str(&value, "%Y-%m-%d")
        .map(Some)
        .map_err(|_| format!("{field}: invalid date, expected YYYY-MM-DD"))
}

struct ParsedAsset {
    name: String,
    asset_type: String,
    status: String,
    location_id: Uuid,
    inventory_number: Option<String>,
    serial_number: Option<String>,
    manufacturer: Option<String>,
    model: Option<String>,
    employee_id: Option<Uuid>,
    department_id: Option<Uuid>,
    purchase_date: Option<NaiveDate>,
    warranty_until: Option<NaiveDate>,
    cost: Option<String>,
    cost_currency: String,
    notes: Option<String>,
}

async fn resolve_location(
    state: &AppState,
    location_id: Option<String>,
    location_name: Option<String>,
) -> Result<Uuid, String> {
    if let Some(id_value) = location_id {
        let id = Uuid::parse_str(&id_value).map_err(|_| "location_id: invalid UUID".to_string())?;
        let exists: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM locations WHERE id = $1 AND is_active = true)",
        )
        .bind(id)
        .fetch_one(&state.pool)
        .await
        .map_err(|err| err.to_string())?;
        if !exists {
            return Err("location_id: location not found or inactive".to_string());
        }
        return Ok(id);
    }
    let Some(name) = location_name else {
        return Err("location is required".to_string());
    };
    if name.contains('/') {
        return resolve_location_path(state, &name).await;
    }
    let ids: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM locations
         WHERE lower(name) = lower($1) AND is_active = true
         ORDER BY name LIMIT 2",
    )
    .bind(&name)
    .fetch_all(&state.pool)
    .await
    .map_err(|err| err.to_string())?;
    match ids.len() {
        0 => Err(format!("location not found: {name}")),
        1 => Ok(ids[0]),
        _ => Err(format!("ambiguous location name: {name}")),
    }
}

async fn resolve_location_path(state: &AppState, path: &str) -> Result<Uuid, String> {
    let segments: Vec<&str> = path
        .split('/')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect();
    if segments.is_empty() {
        return Err("location path is empty".to_string());
    }
    let mut parent_id: Option<Uuid> = None;
    for segment in segments {
        let ids: Vec<Uuid> = if let Some(parent) = parent_id {
            sqlx::query_scalar(
                "SELECT id FROM locations
                 WHERE parent_id = $1 AND lower(name) = lower($2) AND is_active = true
                 ORDER BY name LIMIT 2",
            )
            .bind(parent)
            .bind(segment)
            .fetch_all(&state.pool)
            .await
            .map_err(|err| err.to_string())?
        } else {
            sqlx::query_scalar(
                "SELECT id FROM locations
                 WHERE parent_id IS NULL AND lower(name) = lower($1) AND is_active = true
                 ORDER BY name LIMIT 2",
            )
            .bind(segment)
            .fetch_all(&state.pool)
            .await
            .map_err(|err| err.to_string())?
        };
        match ids.len() {
            0 => {
                return Err(format!(
                    "location path not found: {path} (segment {segment})"
                ));
            }
            1 => parent_id = Some(ids[0]),
            _ => return Err(format!("ambiguous location path segment: {segment}")),
        }
    }
    parent_id.ok_or_else(|| format!("location path not found: {path}"))
}

async fn resolve_employee(
    state: &AppState,
    employee: Option<String>,
    email: Option<String>,
) -> Result<Option<Uuid>, String> {
    let Some(query) = email.or(employee) else {
        return Ok(None);
    };
    let ids: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM employees
         WHERE is_active = true
           AND (lower(COALESCE(email, '')) = lower($1) OR lower(full_name) = lower($1))
         ORDER BY full_name LIMIT 2",
    )
    .bind(&query)
    .fetch_all(&state.pool)
    .await
    .map_err(|err| err.to_string())?;
    match ids.len() {
        0 => Err(format!("employee not found: {query}")),
        1 => Ok(Some(ids[0])),
        _ => Err(format!("ambiguous employee: {query}")),
    }
}

async fn resolve_department(
    state: &AppState,
    department_id: Option<String>,
    department_name: Option<String>,
) -> Result<Option<Uuid>, String> {
    if let Some(id_value) = department_id {
        let id =
            Uuid::parse_str(&id_value).map_err(|_| "department_id: invalid UUID".to_string())?;
        let exists: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM locations WHERE id = $1 AND type = 'department' AND is_active = true)",
        )
        .bind(id)
        .fetch_one(&state.pool)
        .await
        .map_err(|err| err.to_string())?;
        if !exists {
            return Err("department_id: department not found or inactive".to_string());
        }
        return Ok(Some(id));
    }
    let Some(name) = department_name else {
        return Ok(None);
    };
    let ids: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM locations
         WHERE type = 'department' AND is_active = true AND lower(name) = lower($1)
         ORDER BY name LIMIT 2",
    )
    .bind(&name)
    .fetch_all(&state.pool)
    .await
    .map_err(|err| err.to_string())?;
    match ids.len() {
        0 => Err(format!("department not found: {name}")),
        1 => Ok(Some(ids[0])),
        _ => Err(format!("ambiguous department: {name}")),
    }
}

async fn parse_asset_row(
    state: &AppState,
    headers: &HashMap<String, usize>,
    record: &StringRecord,
    seen_inventory: &mut HashSet<String>,
) -> Result<ParsedAsset, String> {
    let name = get_field(record, headers, "name").ok_or_else(|| "name is required".to_string())?;
    let asset_type =
        get_field(record, headers, "type").ok_or_else(|| "type is required".to_string())?;
    validate_asset_type(&asset_type).map_err(|err| format!("invalid type: {}", err.message))?;
    let status = get_field(record, headers, "status").unwrap_or_else(|| "storage".to_string());
    validate_asset_status(&status).map_err(|err| format!("invalid status: {}", err.message))?;

    let location_id = resolve_location(
        state,
        get_field(record, headers, "location_id"),
        get_field(record, headers, "location"),
    )
    .await?;

    let employee_id = resolve_employee(
        state,
        get_field(record, headers, "employee"),
        get_field(record, headers, "employee_email")
            .or_else(|| get_field(record, headers, "email")),
    )
    .await?;
    let department_id = resolve_department(
        state,
        get_field(record, headers, "department_id"),
        get_field(record, headers, "department"),
    )
    .await?;
    if employee_id.is_some() && department_id.is_some() {
        return Err("employee and department cannot both be set".to_string());
    }

    let inventory_number = normalize_inventory(get_field(record, headers, "inventory_number"));
    if let Some(value) = &inventory_number {
        if !seen_inventory.insert(value.to_lowercase()) {
            return Err(format!("duplicate inventory number in file: {value}"));
        }
        let exists: bool =
            sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM assets WHERE inventory_number = $1)")
                .bind(value)
                .fetch_one(&state.pool)
                .await
                .map_err(|err| err.to_string())?;
        if exists {
            return Err(format!("inventory number already exists: {value}"));
        }
    }

    let purchase_date =
        parse_date_value(get_field(record, headers, "purchase_date"), "purchase_date")?;
    let warranty_until = parse_date_value(
        get_field(record, headers, "warranty_until"),
        "warranty_until",
    )?;

    let cost = match get_field(record, headers, "cost") {
        Some(value) => {
            let parsed: f64 = value
                .replace(',', ".")
                .parse()
                .map_err(|_| format!("invalid cost: {value}"))?;
            if !parsed.is_finite() || parsed < 0.0 {
                return Err(format!("invalid cost: {value}"));
            }
            Some(format!("{parsed:.2}"))
        }
        None => None,
    };
    let cost_currency = get_field(record, headers, "cost_currency")
        .map(|value| value.to_uppercase())
        .unwrap_or_else(|| "RUB".to_string());
    if cost_currency.chars().count() != 3 {
        return Err("cost_currency must be a 3-letter ISO code".to_string());
    }

    Ok(ParsedAsset {
        name,
        asset_type,
        status,
        location_id,
        inventory_number,
        serial_number: get_field(record, headers, "serial_number"),
        manufacturer: get_field(record, headers, "manufacturer"),
        model: get_field(record, headers, "model"),
        employee_id,
        department_id,
        purchase_date,
        warranty_until,
        cost,
        cost_currency,
        notes: get_field(record, headers, "notes"),
    })
}

pub async fn import_assets(
    State(state): State<AppState>,
    user: CurrentUser,
    Query(query): Query<ImportQuery>,
    body: String,
) -> Result<Json<Value>, ApiError> {
    user.require_admin()?;
    let dry_run = query.dry_run.unwrap_or(true);

    let mut reader = csv::ReaderBuilder::new()
        .flexible(true)
        .trim(csv::Trim::All)
        .from_reader(body.trim_start_matches('\u{feff}').as_bytes());
    let headers = headers_map(
        reader
            .headers()
            .map_err(|err| ApiError::validation(err.to_string()))?,
    );
    if !headers.contains_key("name") || !headers.contains_key("type") {
        return Err(ApiError::validation(
            "CSV must contain headers: name, type, location, ...",
        ));
    }

    let mut rows_report = Vec::new();
    let mut ok_count = 0usize;
    let mut error_count = 0usize;
    let mut seen_inventory = HashSet::new();
    for (line, record_result) in (2usize..).zip(reader.records()) {
        let current_line = record_result
            .as_ref()
            .ok()
            .and_then(|record| record.position().map(|position| position.line() as usize))
            .unwrap_or(line);
        let record = match record_result {
            Ok(record) => record,
            Err(err) => {
                error_count += 1;
                rows_report.push(json!({
                    "line": current_line,
                    "status": "error",
                    "message": format!("CSV parse error: {err}"),
                }));
                continue;
            }
        };
        if record.iter().all(|value| value.trim().is_empty()) {
            continue;
        }

        let parsed = match parse_asset_row(&state, &headers, &record, &mut seen_inventory).await {
            Ok(parsed) => parsed,
            Err(message) => {
                error_count += 1;
                rows_report.push(json!({
                    "line": current_line,
                    "status": "error",
                    "name": get_field(&record, &headers, "name"),
                    "message": message,
                }));
                continue;
            }
        };

        if dry_run {
            ok_count += 1;
            rows_report.push(json!({
                "line": current_line,
                "status": "ok",
                "name": parsed.name,
                "message": "OK (dry-run)"
            }));
            continue;
        }

        match insert_imported_asset(&state, user.id, &parsed).await {
            Ok((short_code, inventory_number)) => {
                ok_count += 1;
                rows_report.push(json!({
                    "line": current_line,
                    "status": "created",
                    "name": parsed.name,
                    "short_code": short_code,
                    "inventory_number": inventory_number,
                    "message": "Created"
                }));
            }
            Err(message) => {
                error_count += 1;
                rows_report.push(json!({
                    "line": current_line,
                    "status": "error",
                    "name": parsed.name,
                    "message": message,
                }));
            }
        }
    }

    Ok(Json(json!({
        "data": {
            "dry_run": dry_run,
            "total": ok_count + error_count,
            "ok": ok_count,
            "errors": error_count,
            "rows": rows_report
        }
    })))
}

async fn insert_imported_asset(
    state: &AppState,
    actor_id: Uuid,
    parsed: &ParsedAsset,
) -> Result<(String, String), String> {
    let mut tx = state.pool.begin().await.map_err(|err| err.to_string())?;
    let short_code = generate_short_code(&mut tx)
        .await
        .map_err(|err| err.to_string())?;
    let inventory_number = match &parsed.inventory_number {
        Some(value) => value.clone(),
        None => generate_inventory_number(&mut tx, parsed.location_id)
            .await
            .map_err(|err| err.message)?,
    };
    let id = Uuid::now_v7();
    let result = insert_asset_tx(
        &mut tx,
        id,
        actor_id,
        parsed,
        &short_code,
        &inventory_number,
    )
    .await;
    match result {
        Ok(()) => {
            tx.commit().await.map_err(|err| err.to_string())?;
            Ok((short_code, inventory_number))
        }
        Err(sqlx::Error::Database(db_err)) if db_err.is_unique_violation() => {
            Err("inventory number or short code already exists".to_string())
        }
        Err(err) => Err(err.to_string()),
    }
}

async fn insert_asset_tx(
    tx: &mut Transaction<'_, Postgres>,
    id: Uuid,
    actor_id: Uuid,
    parsed: &ParsedAsset,
    short_code: &str,
    inventory_number: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO assets (
            id, short_code, inventory_number, serial_number, name, type,
            manufacturer, model, status, location_id, employee_id, department_id,
            purchase_date, warranty_until, cost, cost_currency, notes
         )
         VALUES (
            $1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12,
            $13, $14, $15::numeric(14, 2), $16, $17
         )",
    )
    .bind(id)
    .bind(short_code)
    .bind(inventory_number)
    .bind(&parsed.serial_number)
    .bind(&parsed.name)
    .bind(&parsed.asset_type)
    .bind(&parsed.manufacturer)
    .bind(&parsed.model)
    .bind(&parsed.status)
    .bind(parsed.location_id)
    .bind(parsed.employee_id)
    .bind(parsed.department_id)
    .bind(parsed.purchase_date)
    .bind(parsed.warranty_until)
    .bind(&parsed.cost)
    .bind(&parsed.cost_currency)
    .bind(&parsed.notes)
    .execute(&mut **tx)
    .await?;

    sqlx::query(
        "INSERT INTO events (id, entity_type, entity_id, event_type, actor_id, payload)
         VALUES ($1, 'asset', $2, 'created', $3, $4)",
    )
    .bind(Uuid::now_v7())
    .bind(id)
    .bind(actor_id)
    .bind(json!({ "short_code": short_code, "imported": true }))
    .execute(&mut **tx)
    .await?;
    Ok(())
}

struct ParsedLocation {
    location_type: String,
    name: String,
    code: Option<String>,
    parent_id: Option<Uuid>,
}

async fn resolve_parent_location(
    state: &AppState,
    parent_id: Option<String>,
    parent_name: Option<String>,
) -> Result<Option<Uuid>, String> {
    if let Some(id_value) = parent_id {
        let id = Uuid::parse_str(&id_value).map_err(|_| "parent_id: invalid UUID".to_string())?;
        let exists: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM locations WHERE id = $1 AND is_active = true)",
        )
        .bind(id)
        .fetch_one(&state.pool)
        .await
        .map_err(|err| err.to_string())?;
        if !exists {
            return Err("parent_id: location not found or inactive".to_string());
        }
        return Ok(Some(id));
    }
    let Some(name) = parent_name else {
        return Ok(None);
    };
    if name.contains('/') {
        return resolve_location_path(state, &name).await.map(Some);
    }
    let ids: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM locations
         WHERE lower(name) = lower($1) AND is_active = true
         ORDER BY name LIMIT 2",
    )
    .bind(&name)
    .fetch_all(&state.pool)
    .await
    .map_err(|err| err.to_string())?;
    match ids.len() {
        0 => Err(format!("parent not found: {name}")),
        1 => Ok(Some(ids[0])),
        _ => Err(format!("ambiguous parent name: {name}")),
    }
}

pub async fn import_locations(
    State(state): State<AppState>,
    user: CurrentUser,
    Query(query): Query<ImportQuery>,
    body: String,
) -> Result<Json<Value>, ApiError> {
    user.require_admin()?;
    let dry_run = query.dry_run.unwrap_or(true);

    let mut reader = csv::ReaderBuilder::new()
        .flexible(true)
        .trim(csv::Trim::All)
        .from_reader(body.trim_start_matches('\u{feff}').as_bytes());
    let headers = headers_map(
        reader
            .headers()
            .map_err(|err| ApiError::validation(err.to_string()))?,
    );
    if !headers.contains_key("type") || !headers.contains_key("name") {
        return Err(ApiError::validation(
            "CSV must contain headers: type, name, parent, ...",
        ));
    }

    let mut rows_report = Vec::new();
    let mut ok_count = 0usize;
    let mut error_count = 0usize;
    for (line, record_result) in (2usize..).zip(reader.records()) {
        let current_line = record_result
            .as_ref()
            .ok()
            .and_then(|record| record.position().map(|position| position.line() as usize))
            .unwrap_or(line);
        let record = match record_result {
            Ok(record) => record,
            Err(err) => {
                error_count += 1;
                rows_report.push(json!({
                    "line": current_line,
                    "status": "error",
                    "message": format!("CSV parse error: {err}"),
                }));
                continue;
            }
        };
        if record.iter().all(|value| value.trim().is_empty()) {
            continue;
        }

        let parsed = async {
            let location_type = get_field(&record, &headers, "type")
                .ok_or_else(|| "type is required".to_string())?;
            validate_location_type(&location_type)
                .map_err(|err| format!("invalid type: {}", err.message))?;
            let name = get_field(&record, &headers, "name")
                .ok_or_else(|| "name is required".to_string())?;
            let parent_id = resolve_parent_location(
                &state,
                get_field(&record, &headers, "parent_id"),
                get_field(&record, &headers, "parent")
                    .or_else(|| get_field(&record, &headers, "parent_name")),
            )
            .await?;
            validate_legal_entity_rule(&state, None, parent_id, &location_type)
                .await
                .map_err(|err| format!("{}: {}", err.code, err.message))?;
            Ok::<ParsedLocation, String>(ParsedLocation {
                location_type,
                name,
                code: get_field(&record, &headers, "code"),
                parent_id,
            })
        }
        .await;

        let parsed = match parsed {
            Ok(parsed) => parsed,
            Err(message) => {
                error_count += 1;
                rows_report.push(json!({
                    "line": current_line,
                    "status": "error",
                    "name": get_field(&record, &headers, "name"),
                    "message": message,
                }));
                continue;
            }
        };

        if dry_run {
            ok_count += 1;
            rows_report.push(json!({
                "line": current_line,
                "status": "ok",
                "name": parsed.name,
                "message": "OK (dry-run)"
            }));
            continue;
        }

        let result = sqlx::query(
            "INSERT INTO locations (id, parent_id, type, name, code)
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(Uuid::now_v7())
        .bind(parsed.parent_id)
        .bind(&parsed.location_type)
        .bind(&parsed.name)
        .bind(&parsed.code)
        .execute(&state.pool)
        .await;

        match result {
            Ok(_) => {
                ok_count += 1;
                rows_report.push(json!({
                    "line": current_line,
                    "status": "created",
                    "name": parsed.name,
                    "message": "Created"
                }));
            }
            Err(err) => {
                error_count += 1;
                rows_report.push(json!({
                    "line": current_line,
                    "status": "error",
                    "name": parsed.name,
                    "message": err.to_string(),
                }));
            }
        }
    }

    Ok(Json(json!({
        "data": {
            "dry_run": dry_run,
            "total": ok_count + error_count,
            "ok": ok_count,
            "errors": error_count,
            "rows": rows_report
        }
    })))
}
