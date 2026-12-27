use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use axum::{
    Json,
    extract::{FromRequestParts, State},
    http::{HeaderMap, HeaderValue, Method, StatusCode, header, request::Parts},
    response::{IntoResponse, Response},
};
use chrono::{DateTime, Utc};
use rand::RngCore;
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::{PgPool, Row};
use uuid::Uuid;

use super::{ApiError, AppState};
use crate::domain::password::{hash_password, verify_password};

pub const SESSION_COOKIE: &str = "tapiora_session";
const SESSION_TTL_DAYS: i64 = 7;
const LOGIN_WINDOW: Duration = Duration::from_secs(15 * 60);
const LOGIN_MAX_FAILURES: usize = 5;
const LOGIN_BLOCK: Duration = Duration::from_secs(15 * 60);

#[derive(Default)]
pub struct LoginRateLimiter {
    inner: Mutex<HashMap<String, Attempts>>,
}

#[derive(Default)]
struct Attempts {
    failures: VecDeque<Instant>,
    blocked_until: Option<Instant>,
}

impl LoginRateLimiter {
    pub fn new() -> Self {
        Self::default()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, Attempts>> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Returns `Err(seconds_left)` when the IP is currently blocked.
    pub fn check(&self, key: &str) -> Result<(), u64> {
        let mut guard = self.lock();
        let now = Instant::now();
        if let Some(entry) = guard.get_mut(key) {
            if let Some(until) = entry.blocked_until {
                if until > now {
                    return Err((until - now).as_secs().max(1));
                }
                entry.blocked_until = None;
                entry.failures.clear();
            }
            while let Some(front) = entry.failures.front() {
                if now.duration_since(*front) > LOGIN_WINDOW {
                    entry.failures.pop_front();
                } else {
                    break;
                }
            }
        }
        Ok(())
    }

    pub fn record_failure(&self, key: &str) {
        let mut guard = self.lock();
        let now = Instant::now();
        let entry = guard.entry(key.to_string()).or_default();
        while let Some(front) = entry.failures.front() {
            if now.duration_since(*front) > LOGIN_WINDOW {
                entry.failures.pop_front();
            } else {
                break;
            }
        }
        entry.failures.push_back(now);
        if entry.failures.len() >= LOGIN_MAX_FAILURES {
            entry.blocked_until = Some(now + LOGIN_BLOCK);
            entry.failures.clear();
        }
    }

    pub fn reset(&self, key: &str) {
        self.lock().remove(key);
    }
}

pub struct CurrentUser {
    pub id: Uuid,
    pub email: String,
    pub full_name: Option<String>,
    pub role: String,
    pub theme: String,
    pub language: String,
    pub dashboard_mode: String,
    pub employee_id: Option<Uuid>,
    pub employee_department_id: Option<Uuid>,
    pub csrf_token: Option<String>,
    pub session_id: Option<Uuid>,
    pub password_expired: bool,
}

impl CurrentUser {
    pub fn require_admin(&self) -> Result<(), ApiError> {
        if self.role == "admin" {
            Ok(())
        } else {
            Err(ApiError::forbidden())
        }
    }

    pub fn to_json(&self) -> Value {
        json!({
            "id": self.id,
            "email": self.email,
            "full_name": self.full_name,
            "role": self.role,
            "theme": self.theme,
            "language": self.language,
            "dashboard_mode": self.dashboard_mode,
            "employee_id": self.employee_id,
            "password_expired": self.password_expired,
        })
    }

    pub fn to_json_with_session(&self) -> Value {
        let mut value = self.to_json();
        if let Some(object) = value.as_object_mut() {
            object.insert("csrf_token".to_string(), json!(self.csrf_token));
            object.insert("session_id".to_string(), json!(self.session_id));
        }
        value
    }
}

fn mutating_method(method: &Method) -> bool {
    matches!(
        *method,
        Method::POST | Method::PUT | Method::PATCH | Method::DELETE
    )
}

fn csrf_valid(headers: &HeaderMap, expected: &str) -> bool {
    headers
        .get("x-csrf-token")
        .and_then(|value| value.to_str().ok())
        .map(|value| value.trim() == expected)
        .unwrap_or(false)
}

fn csrf_error() -> ApiError {
    ApiError::new(
        StatusCode::FORBIDDEN,
        "CSRF_INVALID",
        "CSRF token is missing or invalid",
    )
}

fn password_change_allowed_path(path: &str) -> bool {
    matches!(
        path,
        "/api/v1/auth/me"
            | "/api/v1/auth/password"
            | "/api/v1/auth/logout"
            | "/api/v1/auth/sessions"
    ) || path.starts_with("/api/v1/auth/sessions/")
}

impl FromRequestParts<AppState> for CurrentUser {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let session_token = extract_cookie(&parts.headers, SESSION_COOKIE);
        let bearer = bearer_token(&parts.headers);
        let method = parts.method.clone();
        let path = parts.uri.path().to_string();
        let (row, session_id, csrf_token) = if let Some(token) = bearer {
            let token_hash = hash_token(&token);
            let row = sqlx::query(
                "SELECT u.id, u.email, u.full_name, u.role, u.theme,
                        u.language, u.dashboard_mode, u.employee_id,
                        e.department_id AS employee_department_id, u.is_active,
                        u.password_changed_at,
                        COALESCE((SELECT (value #>> '{}')::bigint FROM settings
                                  WHERE key = 'password_expiry_days'), 0)::bigint AS password_expiry_days
                 FROM api_tokens t
                 JOIN users u ON u.id = t.user_id
                 LEFT JOIN employees e ON e.id = u.employee_id
                 WHERE t.token_hash = $1 AND t.revoked_at IS NULL",
            )
            .bind(&token_hash)
            .fetch_optional(&state.pool)
            .await
            .map_err(ApiError::internal)?
            .ok_or_else(ApiError::unauthorized)?;
            sqlx::query("UPDATE api_tokens SET last_used_at = now() WHERE token_hash = $1")
                .bind(&token_hash)
                .execute(&state.pool)
                .await
                .map_err(ApiError::internal)?;
            (row, None, None)
        } else if let Some(token) = session_token {
            let token_hash = hash_token(&token);
            let row = sqlx::query(
                "SELECT s.id AS session_id, s.csrf_token, u.id, u.email, u.full_name, u.role,
                        u.theme, u.language, u.dashboard_mode, u.employee_id,
                        e.department_id AS employee_department_id, u.is_active,
                        u.password_changed_at,
                        COALESCE((SELECT (value #>> '{}')::bigint FROM settings
                                  WHERE key = 'password_expiry_days'), 0)::bigint AS password_expiry_days
                 FROM sessions s
                 JOIN users u ON u.id = s.user_id
                 LEFT JOIN employees e ON e.id = u.employee_id
                 WHERE s.token_hash = $1 AND s.expires_at > now()",
            )
            .bind(&token_hash)
            .fetch_optional(&state.pool)
            .await
            .map_err(ApiError::internal)?
            .ok_or_else(ApiError::unauthorized)?;
            let session_id: Uuid = row.try_get("session_id").map_err(ApiError::internal)?;
            let csrf_token: String = row.try_get("csrf_token").map_err(ApiError::internal)?;
            let headers = &parts.headers;
            if mutating_method(&method) && !csrf_valid(headers, &csrf_token) {
                return Err(csrf_error());
            }
            (row, Some(session_id), Some(csrf_token))
        } else {
            return Err(ApiError::unauthorized());
        };

        let is_active: bool = row.try_get("is_active").map_err(ApiError::internal)?;
        if !is_active {
            return Err(ApiError::unauthorized());
        }

        let password_changed_at: DateTime<Utc> = row
            .try_get("password_changed_at")
            .map_err(ApiError::internal)?;
        let password_expiry_days: i64 = row
            .try_get("password_expiry_days")
            .map_err(ApiError::internal)?;
        let password_expired =
            super::password_policy::is_expired(password_changed_at, password_expiry_days);
        if password_expired && !password_change_allowed_path(&path) {
            return Err(ApiError::new(
                StatusCode::FORBIDDEN,
                "PASSWORD_EXPIRED",
                "Password has expired; change it in profile",
            ));
        }

        if let Some(session_id) = session_id {
            sqlx::query(
                "UPDATE sessions
                 SET expires_at = now() + make_interval(days => $2), last_seen_at = now()
                 WHERE id = $1",
            )
            .bind(session_id)
            .bind(SESSION_TTL_DAYS as i32)
            .execute(&state.pool)
            .await
            .map_err(ApiError::internal)?;
        }

        Ok(Self {
            id: row.try_get("id").map_err(ApiError::internal)?,
            email: row.try_get("email").map_err(ApiError::internal)?,
            full_name: row.try_get("full_name").map_err(ApiError::internal)?,
            role: row.try_get("role").map_err(ApiError::internal)?,
            theme: row.try_get("theme").map_err(ApiError::internal)?,
            language: row.try_get("language").map_err(ApiError::internal)?,
            dashboard_mode: row.try_get("dashboard_mode").map_err(ApiError::internal)?,
            employee_id: row.try_get("employee_id").map_err(ApiError::internal)?,
            employee_department_id: row
                .try_get("employee_department_id")
                .map_err(ApiError::internal)?,
            csrf_token,
            session_id,
            password_expired,
        })
    }
}

fn bearer_token(headers: &HeaderMap) -> Option<String> {
    let value = headers.get(header::AUTHORIZATION)?.to_str().ok()?.trim();
    let token = value.strip_prefix("Bearer ")?.trim();
    if token.is_empty() {
        None
    } else {
        Some(token.to_string())
    }
}

pub fn hash_token(token: &str) -> String {
    let digest = Sha256::digest(token.as_bytes());
    hex::encode(digest)
}

pub fn random_token() -> String {
    let mut bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut bytes);
    hex::encode(bytes)
}

pub fn extract_cookie(headers: &HeaderMap, name: &str) -> Option<String> {
    let header = headers.get(header::COOKIE)?.to_str().ok()?;
    for part in header.split(';') {
        let part = part.trim();
        if let Some((key, value)) = part.split_once('=')
            && key.trim() == name
        {
            return Some(value.trim().to_string());
        }
    }
    None
}

pub(super) fn client_ip(headers: &HeaderMap) -> String {
    if let Some(forwarded) = headers
        .get("x-forwarded-for")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(',').next())
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        return forwarded.to_string();
    }
    headers
        .get("x-real-ip")
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or("unknown")
        .to_string()
}

pub(super) fn session_cookie(token: &str, secure: bool) -> String {
    let max_age = SESSION_TTL_DAYS * 24 * 60 * 60;
    cookie_header(token, max_age, secure)
}

fn clear_cookie(secure: bool) -> String {
    cookie_header("", 0, secure)
}

fn cookie_header(value: &str, max_age: i64, secure: bool) -> String {
    let mut cookie =
        format!("{SESSION_COOKIE}={value}; Path=/; HttpOnly; SameSite=Lax; Max-Age={max_age}");
    if secure {
        cookie.push_str("; Secure");
    }
    cookie
}

fn with_cookie(mut response: Response, cookie: String) -> Response {
    if let Ok(value) = HeaderValue::from_str(&cookie) {
        response.headers_mut().insert(header::SET_COOKIE, value);
    }
    response
}

fn data_response(body: Value, cookie: Option<String>) -> Response {
    let response = (StatusCode::OK, Json(body)).into_response();
    match cookie {
        Some(cookie) => with_cookie(response, cookie),
        None => response,
    }
}

pub(super) async fn create_session(
    pool: &PgPool,
    user_id: Uuid,
    ip_address: Option<&str>,
    user_agent: Option<&str>,
) -> Result<(String, String), sqlx::Error> {
    let token = random_token();
    let token_hash = hash_token(&token);
    let csrf_token = random_token();
    let user_agent = user_agent.map(|value| value.chars().take(500).collect::<String>());
    sqlx::query(
        "INSERT INTO sessions (id, user_id, token_hash, csrf_token, ip_address, user_agent, expires_at)
         VALUES ($1, $2, $3, $4, $5, $6, now() + make_interval(days => $7))",
    )
    .bind(Uuid::now_v7())
    .bind(user_id)
    .bind(token_hash)
    .bind(&csrf_token)
    .bind(ip_address)
    .bind(user_agent)
    .bind(SESSION_TTL_DAYS as i32)
    .execute(pool)
    .await?;
    Ok((token, csrf_token))
}

pub(super) fn user_agent(headers: &HeaderMap) -> Option<String> {
    headers
        .get(header::USER_AGENT)
        .and_then(|value| value.to_str().ok())
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

async fn verify_password_async(password: String, hash: String) -> Result<bool, ApiError> {
    tokio::task::spawn_blocking(move || verify_password(&password, &hash))
        .await
        .map_err(ApiError::internal)
}

async fn hash_password_async(password: String) -> Result<String, ApiError> {
    tokio::task::spawn_blocking(move || hash_password(&password))
        .await
        .map_err(ApiError::internal)?
        .map_err(ApiError::internal)
}

async fn check_policy_and_history(
    state: &AppState,
    user_id: Uuid,
    new_password: &str,
    current_hash: Option<&str>,
) -> Result<crate::domain::password::PasswordPolicy, ApiError> {
    let policy = super::password_policy::validate_new_password(&state.pool, new_password).await?;
    super::password_policy::check_password_history(
        &state.pool,
        user_id,
        new_password,
        current_hash,
        policy.history_count,
    )
    .await?;
    Ok(policy)
}

fn validate_email(email: &str) -> Result<String, ApiError> {
    let email = email.trim().to_lowercase();
    if email.is_empty() || email.len() > 254 || !email.contains('@') {
        return Err(ApiError::validation("Invalid email"));
    }
    Ok(email)
}

#[derive(Deserialize)]
pub struct LoginRequest {
    email: String,
    password: String,
}

pub async fn login(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<LoginRequest>,
) -> Result<Response, ApiError> {
    let ip = client_ip(&headers);
    if let Err(seconds) = state.rate_limiter.check(&ip) {
        return Err(ApiError::too_many_requests(
            "TOO_MANY_ATTEMPTS",
            format!("Too many login attempts. Try again in {seconds} seconds"),
        ));
    }

    let email = req.email.trim().to_lowercase();
    let mut row = sqlx::query(
        "SELECT id, email, full_name, role, theme, language, dashboard_mode, employee_id,
                password_hash, is_active, password_changed_at,
                COALESCE((SELECT (value #>> '{}')::bigint FROM settings
                          WHERE key = 'password_expiry_days'), 0)::bigint AS password_expiry_days
         FROM users WHERE lower(email) = $1",
    )
    .bind(&email)
    .fetch_optional(&state.pool)
    .await
    .map_err(ApiError::internal)?;

    let invalid = || {
        state.rate_limiter.record_failure(&ip);
        ApiError::new(
            StatusCode::UNAUTHORIZED,
            "INVALID_CREDENTIALS",
            "Invalid email or password",
        )
    };

    let mut authenticated = false;
    if let Some(existing) = &row {
        let is_active: bool = existing.try_get("is_active").map_err(ApiError::internal)?;
        if is_active {
            let password_hash: String = existing
                .try_get("password_hash")
                .map_err(ApiError::internal)?;
            authenticated = verify_password_async(req.password.clone(), password_hash).await?;
        } else {
            return Err(invalid());
        }
    }

    if !authenticated
        && let Some(user_id) = super::sso::ldap_authenticate(&state, &email, &req.password).await?
    {
        let ldap_row = sqlx::query(
            "SELECT id, email, full_name, role, theme, language, dashboard_mode, employee_id,
                    password_changed_at,
                    COALESCE((SELECT (value #>> '{}')::bigint FROM settings
                              WHERE key = 'password_expiry_days'), 0)::bigint AS password_expiry_days
             FROM users WHERE id = $1",
        )
        .bind(user_id)
        .fetch_one(&state.pool)
        .await
        .map_err(ApiError::internal)?;
        row = Some(ldap_row);
        authenticated = true;
    }

    let Some(row) = row.filter(|_| authenticated) else {
        return Err(invalid());
    };

    state.rate_limiter.reset(&ip);

    let user_id: Uuid = row.try_get("id").map_err(ApiError::internal)?;
    let agent = user_agent(&headers);
    let (token, csrf_token) = create_session(&state.pool, user_id, Some(&ip), agent.as_deref())
        .await
        .map_err(ApiError::internal)?;
    let cookie = session_cookie(&token, state.config.cookie_secure());

    let changed_at: DateTime<Utc> = row
        .try_get("password_changed_at")
        .map_err(ApiError::internal)?;
    let expiry_days: i64 = row
        .try_get("password_expiry_days")
        .map_err(ApiError::internal)?;
    let user = json!({
        "id": user_id,
        "email": row.try_get::<String, _>("email").map_err(ApiError::internal)?,
        "full_name": row.try_get::<Option<String>, _>("full_name").map_err(ApiError::internal)?,
        "role": row.try_get::<String, _>("role").map_err(ApiError::internal)?,
        "theme": row.try_get::<String, _>("theme").map_err(ApiError::internal)?,
        "language": row.try_get::<String, _>("language").map_err(ApiError::internal)?,
        "dashboard_mode": row.try_get::<String, _>("dashboard_mode").map_err(ApiError::internal)?,
        "employee_id": row.try_get::<Option<Uuid>, _>("employee_id").map_err(ApiError::internal)?,
        "password_expired": super::password_policy::is_expired(changed_at, expiry_days),
        "csrf_token": csrf_token,
    });

    Ok(data_response(json!({ "data": user }), Some(cookie)))
}

pub async fn logout(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    if let Some(token) = extract_cookie(&headers, SESSION_COOKIE) {
        let token_hash = hash_token(&token);
        let csrf_token: Option<String> =
            sqlx::query_scalar("SELECT csrf_token FROM sessions WHERE token_hash = $1")
                .bind(&token_hash)
                .fetch_optional(&state.pool)
                .await
                .map_err(ApiError::internal)?;
        if let Some(expected) = csrf_token
            && !csrf_valid(&headers, &expected)
        {
            return Err(csrf_error());
        }
        let _ = sqlx::query("DELETE FROM sessions WHERE token_hash = $1")
            .bind(token_hash)
            .execute(&state.pool)
            .await;
    }
    let cookie = clear_cookie(state.config.cookie_secure());
    let response = (
        StatusCode::OK,
        Json(json!({ "data": { "message": "Logged out" } })),
    )
        .into_response();
    Ok(with_cookie(response, cookie))
}

pub async fn me(user: CurrentUser) -> Json<Value> {
    Json(json!({ "data": user.to_json_with_session() }))
}

#[derive(Deserialize)]
pub struct UpdateProfileRequest {
    email: Option<String>,
    full_name: Option<String>,
    theme: Option<String>,
    language: Option<String>,
    dashboard_mode: Option<String>,
}

pub async fn update_me(
    State(state): State<AppState>,
    user: CurrentUser,
    Json(req): Json<UpdateProfileRequest>,
) -> Result<Json<Value>, ApiError> {
    let email = match req.email {
        Some(value) => validate_email(&value)?,
        None => user.email.clone(),
    };

    let full_name = match req.full_name {
        Some(value) => {
            let trimmed = value.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            }
        }
        None => user.full_name.clone(),
    };

    let theme = req.theme.unwrap_or_else(|| user.theme.clone());
    if !matches!(theme.as_str(), "light" | "dark" | "system") {
        return Err(ApiError::validation("Invalid theme"));
    }

    let language = req.language.unwrap_or_else(|| user.language.clone());
    if !matches!(language.as_str(), "ru" | "en") {
        return Err(ApiError::validation("Invalid language"));
    }

    let dashboard_mode = req
        .dashboard_mode
        .unwrap_or_else(|| user.dashboard_mode.clone());
    if !matches!(dashboard_mode.as_str(), "minimal" | "detailed") {
        return Err(ApiError::validation("Invalid dashboard mode"));
    }

    let result = sqlx::query(
        "UPDATE users
         SET email = $1, full_name = $2, theme = $3, language = $4,
             dashboard_mode = $5, updated_at = now()
         WHERE id = $6",
    )
    .bind(&email)
    .bind(&full_name)
    .bind(&theme)
    .bind(&language)
    .bind(&dashboard_mode)
    .bind(user.id)
    .execute(&state.pool)
    .await;

    match result {
        Ok(_) => {}
        Err(err) if is_unique_violation(&err) => {
            return Err(ApiError::conflict("EMAIL_TAKEN", "Email is already in use"));
        }
        Err(err) => return Err(ApiError::internal(err)),
    }

    Ok(Json(json!({
        "data": {
            "id": user.id,
            "email": email,
            "full_name": full_name,
            "role": user.role,
            "theme": theme,
            "language": language,
            "dashboard_mode": dashboard_mode,
            "employee_id": user.employee_id,
            "password_expired": user.password_expired,
        }
    })))
}

#[derive(Deserialize)]
pub struct ChangePasswordRequest {
    current_password: String,
    new_password: String,
}

pub async fn change_password(
    State(state): State<AppState>,
    headers: HeaderMap,
    user: CurrentUser,
    Json(req): Json<ChangePasswordRequest>,
) -> Result<Response, ApiError> {
    let password_hash: String = sqlx::query_scalar("SELECT password_hash FROM users WHERE id = $1")
        .bind(user.id)
        .fetch_one(&state.pool)
        .await
        .map_err(ApiError::internal)?;

    if !verify_password_async(req.current_password, password_hash.clone()).await? {
        return Err(ApiError::bad_request(
            "INVALID_PASSWORD",
            "Current password is incorrect",
        ));
    }

    let policy =
        check_policy_and_history(&state, user.id, &req.new_password, Some(&password_hash)).await?;
    let new_hash = hash_password_async(req.new_password).await?;

    let mut tx = state.pool.begin().await.map_err(ApiError::internal)?;
    super::password_policy::record_password_change(
        &mut tx,
        user.id,
        Some(&password_hash),
        &new_hash,
        policy.history_count,
    )
    .await
    .map_err(ApiError::internal)?;
    sqlx::query("DELETE FROM sessions WHERE user_id = $1")
        .bind(user.id)
        .execute(&mut *tx)
        .await
        .map_err(ApiError::internal)?;
    tx.commit().await.map_err(ApiError::internal)?;

    let ip = client_ip(&headers);
    let agent = user_agent(&headers);
    let (token, csrf_token) = create_session(&state.pool, user.id, Some(&ip), agent.as_deref())
        .await
        .map_err(ApiError::internal)?;
    let cookie = session_cookie(&token, state.config.cookie_secure());

    Ok(data_response(
        json!({ "data": { "message": "Password changed", "csrf_token": csrf_token } }),
        Some(cookie),
    ))
}

#[derive(Deserialize)]
pub struct ResetRequest {
    email: String,
}

pub async fn reset_request(
    State(state): State<AppState>,
    Json(req): Json<ResetRequest>,
) -> Result<Json<Value>, ApiError> {
    let email = req.email.trim().to_lowercase();
    let user_id = sqlx::query_scalar::<_, Uuid>(
        "SELECT id FROM users WHERE lower(email) = $1 AND is_active = true",
    )
    .bind(&email)
    .fetch_optional(&state.pool)
    .await
    .map_err(ApiError::internal)?;

    if let Some(user_id) = user_id {
        let token = random_token();
        let token_hash = hash_token(&token);

        sqlx::query(
            "INSERT INTO password_resets (id, user_id, token_hash, expires_at)
             VALUES ($1, $2, $3, now() + interval '1 hour')",
        )
        .bind(Uuid::now_v7())
        .bind(user_id)
        .bind(&token_hash)
        .execute(&state.pool)
        .await
        .map_err(ApiError::internal)?;

        let link = format!(
            "{}/reset-password?token={}",
            state.config.public_base_url, token
        );
        let body = format!(
            "Для сброса пароля Tapiora перейдите по ссылке (действует 1 час):\n{link}\n\nЕсли вы не запрашивали сброс, проигнорируйте письмо."
        );

        let html = crate::infra::mailer::render_email_html("Сброс пароля Tapiora", &body);
        sqlx::query(
            "INSERT INTO email_outbox (id, to_email, subject, body_text, body_html)
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(Uuid::now_v7())
        .bind(&email)
        .bind("Tapiora — сброс пароля")
        .bind(body)
        .bind(html)
        .execute(&state.pool)
        .await
        .map_err(ApiError::internal)?;
    }

    Ok(Json(json!({
        "data": {
            "message": "If the email exists, a password reset link has been sent"
        }
    })))
}

#[derive(Deserialize)]
pub struct ResetPasswordRequest {
    token: String,
    new_password: String,
}

pub async fn reset_password(
    State(state): State<AppState>,
    Json(req): Json<ResetPasswordRequest>,
) -> Result<Json<Value>, ApiError> {
    let token_hash = hash_token(req.token.trim());
    let row = sqlx::query(
        "SELECT id, user_id FROM password_resets
         WHERE token_hash = $1 AND used_at IS NULL AND expires_at > now()",
    )
    .bind(&token_hash)
    .fetch_optional(&state.pool)
    .await
    .map_err(ApiError::internal)?
    .ok_or_else(|| {
        ApiError::bad_request("INVALID_RESET_TOKEN", "Reset token is invalid or expired")
    })?;

    let reset_id: Uuid = row.try_get("id").map_err(ApiError::internal)?;
    let user_id: Uuid = row.try_get("user_id").map_err(ApiError::internal)?;

    let current_hash = super::password_policy::current_password_hash(&state.pool, user_id).await?;
    let policy =
        check_policy_and_history(&state, user_id, &req.new_password, current_hash.as_deref())
            .await?;
    let new_hash = hash_password_async(req.new_password).await?;

    let mut tx = state.pool.begin().await.map_err(ApiError::internal)?;
    super::password_policy::record_password_change(
        &mut tx,
        user_id,
        current_hash.as_deref(),
        &new_hash,
        policy.history_count,
    )
    .await
    .map_err(ApiError::internal)?;
    sqlx::query("UPDATE password_resets SET used_at = now() WHERE id = $1")
        .bind(reset_id)
        .execute(&mut *tx)
        .await
        .map_err(ApiError::internal)?;
    sqlx::query("DELETE FROM sessions WHERE user_id = $1")
        .bind(user_id)
        .execute(&mut *tx)
        .await
        .map_err(ApiError::internal)?;
    tx.commit().await.map_err(ApiError::internal)?;

    Ok(Json(
        json!({ "data": { "message": "Password has been reset" } }),
    ))
}

pub fn is_unique_violation(err: &sqlx::Error) -> bool {
    match err {
        sqlx::Error::Database(db_err) => db_err.is_unique_violation(),
        _ => false,
    }
}
