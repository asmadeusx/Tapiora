use axum::{
    Json,
    body::Body,
    extract::{Path, State},
    http::{StatusCode, header},
    response::Response,
};
use serde_json::{Value, json};

use super::{ApiError, AppState, auth::CurrentUser};

fn csv_escape(value: &str) -> String {
    if value.contains([';', '"', '\n', '\r']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_string()
    }
}

pub async fn export_1c_assets(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<Response<Body>, ApiError> {
    if user.role == "employee" {
        return Err(ApiError::forbidden());
    }
    let rows = sqlx::query(
        "SELECT a.short_code, a.inventory_number, a.name, a.type, a.status,
                a.serial_number, a.manufacturer, a.model, l.name AS location_name,
                e.full_name AS employee_name, d.name AS department_name,
                a.purchase_date, a.warranty_until, a.cost::float8 AS cost,
                a.cost_currency, a.notes
         FROM assets a
         JOIN locations l ON l.id = a.location_id
         LEFT JOIN employees e ON e.id = a.employee_id
         LEFT JOIN locations d ON d.id = a.department_id
         ORDER BY a.short_code ASC",
    )
    .fetch_all(&state.pool)
    .await
    .map_err(ApiError::internal)?;

    let mut output = String::from(
        "short_code;inventory_number;name;type;status;serial_number;manufacturer;model;location;employee;department;purchase_date;warranty_until;cost;currency;notes\n",
    );
    for row in &rows {
        use sqlx::Row;
        let text = |column: &str| -> Result<String, ApiError> {
            let value: Option<String> = row.try_get(column).map_err(ApiError::internal)?;
            Ok(csv_escape(value.as_deref().unwrap_or("")))
        };
        let short_code = text("short_code")?;
        let inventory = text("inventory_number")?;
        let name = text("name")?;
        let asset_type = text("type")?;
        let status = text("status")?;
        let serial = text("serial_number")?;
        let manufacturer = text("manufacturer")?;
        let model = text("model")?;
        let location = text("location_name")?;
        let employee = text("employee_name")?;
        let department = text("department_name")?;
        let purchase: Option<chrono::NaiveDate> =
            row.try_get("purchase_date").map_err(ApiError::internal)?;
        let warranty: Option<chrono::NaiveDate> =
            row.try_get("warranty_until").map_err(ApiError::internal)?;
        let cost: Option<f64> = row.try_get("cost").map_err(ApiError::internal)?;
        let currency = text("cost_currency")?;
        let notes = text("notes")?;
        output.push_str(&format!(
            "{short_code};{inventory};{name};{asset_type};{status};{serial};{manufacturer};{model};{location};{employee};{department};{};{};{};{currency};{notes}\n",
            purchase.map(|d| d.format("%Y-%m-%d").to_string()).unwrap_or_default(),
            warranty.map(|d| d.format("%Y-%m-%d").to_string()).unwrap_or_default(),
            cost.map(|value| format!("{value:.2}")).unwrap_or_default(),
        ));
    }

    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "text/csv; charset=utf-8")
        .header(
            header::CONTENT_DISPOSITION,
            "attachment; filename=\"tapiora-1c-assets.csv\"",
        )
        .body(Body::from(output))
        .map_err(ApiError::internal)
}

pub async fn import_template(Path(kind): Path<String>) -> Result<Response<Body>, ApiError> {
    let header = match kind.as_str() {
        "assets" => {
            "name,type,status,location,serial_number,manufacturer,model,employee,department,purchase_date,warranty_until,cost,cost_currency,notes,inventory_number\n"
        }
        "locations" => "type,name,code,parent,notes\n",
        _ => return Err(ApiError::not_found()),
    };
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "text/csv; charset=utf-8")
        .header(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{kind}-template.csv\""),
        )
        .body(Body::from(header))
        .map_err(ApiError::internal)
}

pub async fn integrations_info(user: CurrentUser) -> Result<Json<Value>, ApiError> {
    if user.role == "employee" {
        return Err(ApiError::forbidden());
    }
    Ok(Json(json!({
        "data": {
            "exports": {
                "1c_assets_csv": "/api/v1/integrations/1c/assets.csv"
            },
            "import_templates": {
                "assets": "/api/v1/import/templates/assets",
                "locations": "/api/v1/import/templates/locations"
            }
        }
    })))
}
