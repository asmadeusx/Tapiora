use axum::{
    Json,
    body::Bytes,
    extract::{Path, Query, State},
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::Row;
use uuid::Uuid;

use super::{ApiError, AppState, auth::CurrentUser};

const MAX_ATTACHMENT_BYTES: usize = 10 * 1024 * 1024;
const ALLOWED_EXTENSIONS: [&str; 10] = [
    "pdf", "png", "jpg", "jpeg", "webp", "txt", "csv", "doc", "docx", "xlsx",
];

#[derive(Deserialize)]
pub struct UploadQuery {
    filename: String,
}

#[derive(Deserialize)]
pub struct DownloadQuery {
    inline: Option<bool>,
}

fn clean_filename(value: &str) -> String {
    value
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("file")
        .trim()
        .chars()
        .filter(|ch| !ch.is_control())
        .take(200)
        .collect::<String>()
}

fn content_type_for(filename: &str) -> &'static str {
    let extension = filename
        .rsplit_once('.')
        .map(|(_, ext)| ext.to_lowercase())
        .unwrap_or_default();
    match extension.as_str() {
        "pdf" => "application/pdf",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "txt" => "text/plain; charset=utf-8",
        "csv" => "text/csv; charset=utf-8",
        "doc" => "application/msword",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        _ => "application/octet-stream",
    }
}

fn ensure_allowed(user: &CurrentUser) -> Result<(), ApiError> {
    if user.role == "employee" {
        return Err(ApiError::forbidden());
    }
    Ok(())
}

pub async fn list_location_attachments(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(location_id): Path<Uuid>,
) -> Result<Json<Value>, ApiError> {
    ensure_allowed(&user)?;
    let exists: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM locations WHERE id = $1)")
        .bind(location_id)
        .fetch_one(&state.pool)
        .await
        .map_err(ApiError::internal)?;
    if !exists {
        return Err(ApiError::not_found());
    }
    let rows = sqlx::query(
        "SELECT id, location_id, filename, content_type, size_bytes, uploaded_by, created_at
         FROM location_attachments WHERE location_id = $1 ORDER BY created_at DESC",
    )
    .bind(location_id)
    .fetch_all(&state.pool)
    .await
    .map_err(ApiError::internal)?;
    let mut data = Vec::with_capacity(rows.len());
    for row in &rows {
        data.push(json!({
            "id": row.try_get::<Uuid, _>("id").map_err(ApiError::internal)?,
            "location_id": row.try_get::<Uuid, _>("location_id").map_err(ApiError::internal)?,
            "filename": row.try_get::<String, _>("filename").map_err(ApiError::internal)?,
            "content_type": row.try_get::<Option<String>, _>("content_type").map_err(ApiError::internal)?,
            "size_bytes": row.try_get::<i64, _>("size_bytes").map_err(ApiError::internal)?,
            "uploaded_by": row.try_get::<Option<Uuid>, _>("uploaded_by").map_err(ApiError::internal)?,
            "created_at": row.try_get::<DateTime<Utc>, _>("created_at").map_err(ApiError::internal)?,
        }));
    }
    Ok(Json(json!({ "data": data })))
}

pub async fn upload_location_attachment(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(location_id): Path<Uuid>,
    Query(query): Query<UploadQuery>,
    body: Bytes,
) -> Result<Json<Value>, ApiError> {
    ensure_allowed(&user)?;
    user.require_admin()?;
    let exists: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM locations WHERE id = $1)")
        .bind(location_id)
        .fetch_one(&state.pool)
        .await
        .map_err(ApiError::internal)?;
    if !exists {
        return Err(ApiError::not_found());
    }
    if body.is_empty() {
        return Err(ApiError::validation("File is empty"));
    }
    if body.len() > MAX_ATTACHMENT_BYTES {
        return Err(ApiError::bad_request(
            "FILE_TOO_LARGE",
            "File exceeds 10 MB limit",
        ));
    }
    let filename = clean_filename(&query.filename);
    if filename.is_empty() {
        return Err(ApiError::validation("Filename is required"));
    }
    let extension = filename
        .rsplit_once('.')
        .map(|(_, ext)| ext.to_lowercase())
        .unwrap_or_default();
    if !ALLOWED_EXTENSIONS.contains(&extension.as_str()) {
        return Err(ApiError::validation(
            "File type is not allowed (pdf, png, jpg, webp, txt, csv, doc, docx, xlsx)",
        ));
    }

    let dir = &state.config.attachments_dir;
    tokio::fs::create_dir_all(dir)
        .await
        .map_err(ApiError::internal)?;
    let stored_name = format!("{}.{}", Uuid::now_v7(), extension);
    let path = std::path::Path::new(dir).join(&stored_name);
    tokio::fs::write(&path, &body)
        .await
        .map_err(ApiError::internal)?;

    let id = Uuid::now_v7();
    let result = sqlx::query(
        "INSERT INTO location_attachments
            (id, location_id, filename, content_type, size_bytes, stored_name, uploaded_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(id)
    .bind(location_id)
    .bind(&filename)
    .bind(content_type_for(&filename))
    .bind(body.len() as i64)
    .bind(&stored_name)
    .bind(user.id)
    .execute(&state.pool)
    .await;
    if let Err(err) = result {
        let _ = tokio::fs::remove_file(&path).await;
        return Err(ApiError::internal(err));
    }
    Ok(Json(json!({
        "data": {
            "id": id,
            "location_id": location_id,
            "filename": filename,
            "size_bytes": body.len(),
            "content_type": content_type_for(&filename),
            "created_at": Utc::now(),
        }
    })))
}

pub async fn download_location_attachment(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((location_id, attachment_id)): Path<(Uuid, Uuid)>,
    Query(query): Query<DownloadQuery>,
) -> Result<Response, ApiError> {
    ensure_allowed(&user)?;
    let row = sqlx::query(
        "SELECT filename, content_type, stored_name FROM location_attachments
         WHERE id = $1 AND location_id = $2",
    )
    .bind(attachment_id)
    .bind(location_id)
    .fetch_optional(&state.pool)
    .await
    .map_err(ApiError::internal)?
    .ok_or_else(ApiError::not_found)?;
    let filename: String = row.try_get("filename").map_err(ApiError::internal)?;
    let content_type: Option<String> = row.try_get("content_type").map_err(ApiError::internal)?;
    let stored_name: String = row.try_get("stored_name").map_err(ApiError::internal)?;
    let path = std::path::Path::new(&state.config.attachments_dir).join(stored_name);
    let bytes = tokio::fs::read(&path)
        .await
        .map_err(|_| ApiError::not_found())?;

    let safe_name = filename.replace('"', "'");
    let disposition = if query.inline.unwrap_or(false) {
        format!("inline; filename=\"{safe_name}\"")
    } else {
        format!("attachment; filename=\"{safe_name}\"")
    };
    let mut response = (StatusCode::OK, bytes).into_response();
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_str(
            content_type
                .as_deref()
                .unwrap_or("application/octet-stream"),
        )
        .unwrap_or_else(|_| HeaderValue::from_static("application/octet-stream")),
    );
    if let Ok(value) = HeaderValue::from_str(&disposition) {
        response
            .headers_mut()
            .insert(header::CONTENT_DISPOSITION, value);
    }
    Ok(response)
}

pub async fn delete_location_attachment(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((location_id, attachment_id)): Path<(Uuid, Uuid)>,
) -> Result<Json<Value>, ApiError> {
    ensure_allowed(&user)?;
    user.require_admin()?;
    let row = sqlx::query(
        "DELETE FROM location_attachments WHERE id = $1 AND location_id = $2
         RETURNING stored_name",
    )
    .bind(attachment_id)
    .bind(location_id)
    .fetch_optional(&state.pool)
    .await
    .map_err(ApiError::internal)?
    .ok_or_else(ApiError::not_found)?;
    let stored_name: String = row.try_get("stored_name").map_err(ApiError::internal)?;
    let path = std::path::Path::new(&state.config.attachments_dir).join(stored_name);
    let _ = tokio::fs::remove_file(path).await;
    Ok(Json(json!({ "data": { "message": "Deleted" } })))
}
