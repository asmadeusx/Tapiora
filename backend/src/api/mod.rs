use std::sync::Arc;

use axum::{Router, extract::DefaultBodyLimit, routing::get, routing::patch, routing::post};
use sqlx::PgPool;
use tower_http::trace::TraceLayer;

use crate::infra::config::Config;

mod asset_actions;
mod assets;
mod auth;
mod dashboard;
mod employees;
mod error;
mod health;
mod import;
mod locations;
mod qr;
mod reports;
mod setup;
mod users;

pub use error::ApiError;

#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub config: Config,
    pub rate_limiter: Arc<auth::LoginRateLimiter>,
}

impl AppState {
    pub fn new(pool: PgPool, config: Config) -> Self {
        Self {
            pool,
            config,
            rate_limiter: Arc::new(auth::LoginRateLimiter::new()),
        }
    }
}

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/healthz", get(health::healthz))
        .route("/readyz", get(health::readyz))
        .route("/api/setup/status", get(setup::status))
        .route("/api/setup/init", post(setup::init))
        .route("/api/v1/auth/login", post(auth::login))
        .route("/api/v1/auth/logout", post(auth::logout))
        .route(
            "/api/v1/auth/me",
            get(auth::me).put(auth::update_me).patch(auth::update_me),
        )
        .route(
            "/api/v1/auth/password",
            post(auth::change_password).put(auth::change_password),
        )
        .route(
            "/api/v1/auth/password/reset-request",
            post(auth::reset_request),
        )
        .route("/api/v1/auth/password/reset", post(auth::reset_password))
        .route(
            "/api/v1/users",
            get(users::list_users).post(users::create_user),
        )
        .route("/api/v1/users/{id}", patch(users::update_user))
        .route(
            "/api/v1/users/{id}/reset-password",
            post(users::reset_temp_password),
        )
        .route(
            "/api/v1/employees",
            get(employees::list_employees).post(employees::create_employee),
        )
        .route(
            "/api/v1/employees/{id}",
            get(employees::get_employee)
                .patch(employees::update_employee)
                .delete(employees::deactivate_employee),
        )
        .route(
            "/api/v1/assets",
            get(assets::list_assets).post(assets::create_asset),
        )
        .route(
            "/api/v1/assets/by-code/{short_code}",
            get(assets::get_asset_by_code),
        )
        .route(
            "/api/v1/assets/{id}",
            get(assets::get_asset).patch(assets::update_asset),
        )
        .route("/api/v1/assets/{id}/qr.png", get(qr::asset_qr))
        .route("/api/v1/assets/{id}/history", get(asset_actions::history))
        .route(
            "/api/v1/assets/{id}/actions/assign",
            post(asset_actions::assign),
        )
        .route(
            "/api/v1/assets/{id}/actions/assign-department",
            post(asset_actions::assign_department),
        )
        .route(
            "/api/v1/assets/{id}/actions/return",
            post(asset_actions::return_asset),
        )
        .route(
            "/api/v1/assets/{id}/actions/repair",
            post(asset_actions::repair),
        )
        .route(
            "/api/v1/assets/{id}/actions/repair-return",
            post(asset_actions::repair_return),
        )
        .route(
            "/api/v1/assets/{id}/actions/from-repair",
            post(asset_actions::repair_return),
        )
        .route(
            "/api/v1/assets/{id}/actions/write-off",
            post(asset_actions::write_off),
        )
        .route(
            "/api/v1/assets/{id}/actions/move",
            post(asset_actions::move_asset),
        )
        .route("/api/v1/dashboard", get(dashboard::dashboard))
        .route("/api/v1/reports/what-who", get(reports::what_who))
        .route(
            "/api/v1/reports/what-departments",
            get(reports::what_departments),
        )
        .route("/api/v1/reports/warranty", get(reports::warranty))
        .route("/api/v1/reports/export.xlsx", get(reports::export_xlsx))
        .route("/api/v1/import/assets", post(import::import_assets))
        .route("/api/v1/import/locations", post(import::import_locations))
        .route(
            "/api/v1/locations",
            get(locations::list_locations).post(locations::create_location),
        )
        .route("/api/v1/locations/tree", get(locations::locations_tree))
        .route(
            "/api/v1/locations/{id}",
            get(locations::get_location)
                .patch(locations::update_location)
                .delete(locations::deactivate_location),
        )
        .route(
            "/api/v1/locations/{id}/move",
            post(locations::move_location),
        )
        .fallback(not_found)
        .layer(DefaultBodyLimit::max(10 * 1024 * 1024))
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

async fn not_found() -> ApiError {
    ApiError::not_found()
}
