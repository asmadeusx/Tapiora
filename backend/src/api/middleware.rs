use std::time::Instant;

use axum::{
    extract::{Request, State},
    http::{HeaderName, HeaderValue},
    middleware::Next,
    response::Response,
};
use uuid::Uuid;

use super::AppState;
use crate::infra::{metrics, sentry};

const REQUEST_ID_HEADER: HeaderName = HeaderName::from_static("x-request-id");

pub async fn request_context(
    State(state): State<AppState>,
    request: Request,
    next: Next,
) -> Response {
    let request_id = request
        .headers()
        .get(&REQUEST_ID_HEADER)
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| !value.is_empty() && value.len() <= 128)
        .map(ToString::to_string)
        .unwrap_or_else(|| Uuid::now_v7().to_string());
    let method = request.method().clone();
    let path = request.uri().path().to_string();
    let start = Instant::now();

    let mut response = next.run(request).await;
    let status = response.status().as_u16();
    let duration = start.elapsed();

    if let Ok(value) = HeaderValue::from_str(&request_id) {
        response.headers_mut().insert(REQUEST_ID_HEADER, value);
    }

    metrics::record_request(method.as_str(), status, duration);
    tracing::info!(
        request_id = %request_id,
        method = %method,
        path = %path,
        status,
        duration_ms = duration.as_millis() as u64,
        "http request completed"
    );

    if status >= 500 {
        let pool = state.pool.clone();
        let request_id_db = request_id.clone();
        let method_db = method.to_string();
        let path_db = path.clone();
        tokio::spawn(async move {
            if let Err(err) = sqlx::query(
                "INSERT INTO error_events (id, request_id, method, path, status)
                 VALUES ($1, $2, $3, $4, $5)",
            )
            .bind(Uuid::now_v7())
            .bind(&request_id_db)
            .bind(&method_db)
            .bind(&path_db)
            .bind(status as i32)
            .execute(&pool)
            .await
            {
                tracing::warn!(error = %err, "failed to persist error event");
            }
        });
        if let Some(dsn) = state.config.sentry_dsn.clone() {
            let request_id_sentry = request_id.clone();
            let method_sentry = method.to_string();
            let path_sentry = path.clone();
            tokio::spawn(async move {
                sentry::capture_error(
                    &dsn,
                    &request_id_sentry,
                    &method_sentry,
                    &path_sentry,
                    status,
                )
                .await;
            });
        }
    }

    response
}
