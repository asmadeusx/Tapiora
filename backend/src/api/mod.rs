use std::sync::Arc;

use axum::{
    Router,
    extract::DefaultBodyLimit,
    middleware::from_fn_with_state,
    routing::{delete, get, patch, post},
};
use sqlx::PgPool;
use tower_http::trace::TraceLayer;

use crate::infra::config::Config;

mod asset_actions;
mod assets;
mod attachments;
mod audit;
mod auth;
mod dashboard;
mod employees;
mod error;
mod health;
mod import;
mod integrations;
mod inventory;
mod licenses;
mod location_attachments;
mod locations;
mod middleware;
mod notifications;
mod password_policy;
mod qr;
mod reports;
mod search;
mod sessions;
mod settings;
mod setup;
mod sso;
mod system;
mod tokens;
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
    let middleware_state = state.clone();
    Router::new()
        .route("/healthz", get(health::healthz))
        .route("/readyz", get(health::readyz))
        .route("/metrics", get(system::metrics_endpoint))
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
        .route("/api/v1/auth/sessions", get(sessions::list_sessions))
        .route(
            "/api/v1/auth/sessions/{id}",
            delete(sessions::revoke_session),
        )
        .route(
            "/api/v1/auth/sessions/revoke-others",
            post(sessions::revoke_other_sessions),
        )
        .route("/api/v1/system/health", get(system::system_health))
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
        .route(
            "/api/v1/assets/{id}/attachments",
            get(attachments::list_attachments).post(attachments::upload_attachment),
        )
        .route(
            "/api/v1/assets/{id}/attachments/{attachment_id}",
            get(attachments::download_attachment).delete(attachments::delete_attachment),
        )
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
        .route("/api/v1/search", get(search::global_search))
        .route(
            "/api/v1/notifications",
            get(notifications::list_notifications),
        )
        .route("/api/v1/audit", get(audit::list_audit))
        .route(
            "/api/v1/settings",
            get(settings::get_settings).put(settings::update_settings),
        )
        .route("/api/v1/settings/basic", get(settings::get_basic_settings))
        .route(
            "/api/v1/tokens",
            get(tokens::list_tokens).post(tokens::create_token),
        )
        .route("/api/v1/tokens/{id}/revoke", post(tokens::revoke_token))
        .route(
            "/api/v1/licenses",
            get(licenses::list_licenses).post(licenses::create_license),
        )
        .route(
            "/api/v1/licenses/{id}",
            patch(licenses::update_license).delete(licenses::deactivate_license),
        )
        .route(
            "/api/v1/inventory",
            get(inventory::list_sessions).post(inventory::create_session),
        )
        .route("/api/v1/inventory/{id}", get(inventory::get_session))
        .route("/api/v1/inventory/{id}/scan", post(inventory::scan_item))
        .route(
            "/api/v1/inventory/{id}/close",
            post(inventory::close_session),
        )
        .route("/api/v1/auth/sso/status", get(sso::sso_status))
        .route("/api/v1/auth/oidc/start", get(sso::oidc_start))
        .route("/api/v1/auth/oidc/callback", get(sso::oidc_callback))
        .route("/api/v1/reports/what-who", get(reports::what_who))
        .route(
            "/api/v1/reports/what-departments",
            get(reports::what_departments),
        )
        .route("/api/v1/reports/warranty", get(reports::warranty))
        .route("/api/v1/reports/export.xlsx", get(reports::export_xlsx))
        .route("/api/v1/reports/export.csv", get(reports::export_csv))
        .route("/api/v1/import/assets", post(import::import_assets))
        .route("/api/v1/import/locations", post(import::import_locations))
        .route(
            "/api/v1/locations",
            get(locations::list_locations).post(locations::create_location),
        )
        .route("/api/v1/locations/tree", get(locations::locations_tree))
        .route(
            "/api/v1/locations/{id}/attachments",
            get(location_attachments::list_location_attachments)
                .post(location_attachments::upload_location_attachment),
        )
        .route(
            "/api/v1/locations/{id}/attachments/{attachment_id}",
            get(location_attachments::download_location_attachment)
                .delete(location_attachments::delete_location_attachment),
        )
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
        .route(
            "/api/v1/integrations/1c/assets.csv",
            get(integrations::export_1c_assets),
        )
        .route("/api/v1/integrations", get(integrations::integrations_info))
        .route(
            "/api/v1/import/templates/{kind}",
            get(integrations::import_template),
        )
        .fallback(not_found)
        .layer(DefaultBodyLimit::max(10 * 1024 * 1024))
        .layer(TraceLayer::new_for_http())
        .layer(from_fn_with_state(
            middleware_state,
            middleware::request_context,
        ))
        .with_state(state)
}

async fn not_found() -> ApiError {
    ApiError::not_found()
}
