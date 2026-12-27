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

use super::{ApiError, AppState, assets::ensure_asset_visible, auth::CurrentUser};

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

pub async fn list_attachments(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(asset_id): Path<Uuid>,
) -> Result<Json<Value>, ApiError> {
    ensure_asset_visible(&state, &user, asset_id).await?;
    let rows = sqlx::query(
        "SELECT id, asset_id, filename, content_type, size_bytes, uploaded_by, created_at
         FROM asset_attachments WHERE asset_id = $1 ORDER BY created_at DESC",
    )
    .bind(asset_id)
    .fetch_all(&state.pool)
    .await
    .map_err(ApiError::internal)?;
    let mut data = Vec::with_capacity(rows.len());
    for row in &rows {
        data.push(json!({
            "id": row.try_get::<Uuid, _>("id").map_err(ApiError::internal)?,
            "asset_id": row.try_get::<Uuid, _>("asset_id").map_err(ApiError::internal)?,
            "filename": row.try_get::<String, _>("filename").map_err(ApiError::internal)?,
            "content_type": row.try_get::<Option<String>, _>("content_type").map_err(ApiError::internal)?,
            "size_bytes": row.try_get::<i64, _>("size_bytes").map_err(ApiError::internal)?,
            "uploaded_by": row.try_get::<Option<Uuid>, _>("uploaded_by").map_err(ApiError::internal)?,
            "created_at": row.try_get::<DateTime<Utc>, _>("created_at").map_err(ApiError::internal)?,
        }));
    }
    Ok(Json(json!({ "data": data })))
}

pub async fn upload_attachment(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(asset_id): Path<Uuid>,
    Query(query): Query<UploadQuery>,
    body: Bytes,
) -> Result<Json<Value>, ApiError> {
    ensure_asset_visible(&state, &user, asset_id).await?;
    user.require_admin()?;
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
    let stored_name = if extension.is_empty() {
        Uuid::now_v7().to_string()
    } else {
        format!("{}.{}", Uuid::now_v7(), extension)
    };
    let path = std::path::Path::new(dir).join(&stored_name);
    tokio::fs::write(&path, &body)
        .await
        .map_err(ApiError::internal)?;

    let id = Uuid::now_v7();
    let result = sqlx::query(
        "INSERT INTO asset_attachments
            (id, asset_id, filename, content_type, size_bytes, stored_name, uploaded_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(id)
    .bind(asset_id)
    .bind(&filename)
    .bind(
        query
            .filename
            .rsplit_once('.')
            .map(|(_, ext)| match ext.to_lowercase().as_str() {
                "pdf" => "application/pdf",
                "png" => "image/png",
                "jpg" | "jpeg" => "image/jpeg",
                "webp" => "image/webp",
                "txt" => "text/plain",
                "csv" => "text/csv",
                _ => "application/octet-stream",
            }),
    )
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
            "asset_id": asset_id,
            "filename": filename,
            "size_bytes": body.len(),
            "created_at": Utc::now(),
        }
    })))
}

pub async fn download_attachment(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((asset_id, attachment_id)): Path<(Uuid, Uuid)>,
    Query(query): Query<DownloadQuery>,
) -> Result<Response, ApiError> {
    ensure_asset_visible(&state, &user, asset_id).await?;
    let row = sqlx::query(
        "SELECT filename, content_type, stored_name FROM asset_attachments
         WHERE id = $1 AND asset_id = $2",
    )
    .bind(attachment_id)
    .bind(asset_id)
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
    let header_value = if query.inline.unwrap_or(false) {
        format!("inline; filename=\"{safe_name}\"")
    } else {
        format!("attachment; filename=\"{safe_name}\"")
    };
    if let Ok(disposition) = HeaderValue::from_str(&header_value) {
        response
            .headers_mut()
            .insert(header::CONTENT_DISPOSITION, disposition);
    }
    Ok(response)
}

pub async fn delete_attachment(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((asset_id, attachment_id)): Path<(Uuid, Uuid)>,
) -> Result<Json<Value>, ApiError> {
    ensure_asset_visible(&state, &user, asset_id).await?;
    user.require_admin()?;
    let row = sqlx::query(
        "DELETE FROM asset_attachments WHERE id = $1 AND asset_id = $2
         RETURNING stored_name",
    )
    .bind(attachment_id)
    .bind(asset_id)
    .fetch_optional(&state.pool)
    .await
    .map_err(ApiError::internal)?
    .ok_or_else(ApiError::not_found)?;
    let stored_name: String = row.try_get("stored_name").map_err(ApiError::internal)?;
    let path = std::path::Path::new(&state.config.attachments_dir).join(stored_name);
    let _ = tokio::fs::remove_file(path).await;
    Ok(Json(json!({ "data": { "message": "Deleted" } })))
}
