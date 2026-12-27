use std::io::Cursor;

use axum::{
    extract::{Path, State},
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use image::{ImageFormat, Luma};
use qrcode::{EcLevel, QrCode};
use uuid::Uuid;

use super::{ApiError, AppState, assets::ensure_asset_visible, auth::CurrentUser};

pub async fn asset_qr(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
) -> Result<Response, ApiError> {
    ensure_asset_visible(&state, &user, id).await?;
    let short_code: Option<String> =
        sqlx::query_scalar("SELECT short_code FROM assets WHERE id = $1")
            .bind(id)
            .fetch_optional(&state.pool)
            .await
            .map_err(ApiError::internal)?;
    let Some(short_code) = short_code else {
        return Err(ApiError::not_found());
    };

    let url = format!(
        "{}/a/{}",
        state.config.public_base_url.trim_end_matches('/'),
        short_code
    );
    let code = QrCode::with_error_correction_level(url.as_bytes(), EcLevel::M)
        .map_err(ApiError::internal)?;
    let image = code
        .render::<Luma<u8>>()
        .min_dimensions(320, 320)
        .quiet_zone(true)
        .build();
    let mut png = Vec::new();
    image
        .write_to(&mut Cursor::new(&mut png), ImageFormat::Png)
        .map_err(ApiError::internal)?;

    let mut response = (StatusCode::OK, png).into_response();
    response
        .headers_mut()
        .insert(header::CONTENT_TYPE, HeaderValue::from_static("image/png"));
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("public, max-age=86400"),
    );
    Ok(response)
}
