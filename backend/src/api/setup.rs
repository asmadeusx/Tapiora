use axum::{Json, extract::State};
use serde_json::{Value, json};

use super::{ApiError, AppState};

pub async fn status(State(state): State<AppState>) -> Result<Json<Value>, ApiError> {
    let has_users: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM users)")
        .fetch_one(&state.pool)
        .await
        .map_err(ApiError::internal)?;

    Ok(Json(json!({ "needs_setup": !has_users })))
}
