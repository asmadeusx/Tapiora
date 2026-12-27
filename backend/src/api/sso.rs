use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use axum::{
    Json,
    body::Body,
    extract::{Query, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::Response,
};
use reqwest::Url;
use serde::Deserialize;
use serde_json::{Value, json};
use uuid::Uuid;

use super::{
    ApiError, AppState,
    auth::{client_ip, create_session, random_token, session_cookie, user_agent},
};
use crate::domain::password::hash_password;

#[derive(Clone)]
struct OidcStateEntry {
    expires_at: Instant,
    next: String,
}

static OIDC_STATES: OnceLock<Mutex<HashMap<String, OidcStateEntry>>> = OnceLock::new();

fn states() -> &'static Mutex<HashMap<String, OidcStateEntry>> {
    OIDC_STATES.get_or_init(|| Mutex::new(HashMap::new()))
}

async fn setting_str(pool: &sqlx::PgPool, key: &str) -> Option<String> {
    let value: Option<Value> = sqlx::query_scalar("SELECT value FROM settings WHERE key = $1")
        .bind(key)
        .fetch_optional(pool)
        .await
        .ok()
        .flatten();
    value
        .and_then(|value| value.as_str().map(ToString::to_string))
        .map(|text| text.trim().to_string())
        .filter(|text| !text.is_empty())
}

async fn setting_bool(pool: &sqlx::PgPool, key: &str) -> bool {
    let value: Option<Value> = sqlx::query_scalar("SELECT value FROM settings WHERE key = $1")
        .bind(key)
        .fetch_optional(pool)
        .await
        .ok()
        .flatten();
    value.and_then(|value| value.as_bool()).unwrap_or(false)
}

fn safe_next(next: Option<String>) -> String {
    match next {
        Some(value) if value.starts_with('/') && !value.starts_with("//") => value,
        _ => "/".to_string(),
    }
}

pub async fn sso_status(State(state): State<AppState>) -> Json<Value> {
    let oidc_enabled = setting_bool(&state.pool, "oidc_enabled").await
        && setting_str(&state.pool, "oidc_issuer").await.is_some()
        && setting_str(&state.pool, "oidc_client_id").await.is_some();
    let ldap_enabled = setting_bool(&state.pool, "ldap_enabled").await
        && setting_str(&state.pool, "ldap_url").await.is_some();
    Json(json!({ "oidc_enabled": oidc_enabled, "ldap_enabled": ldap_enabled }))
}

#[derive(Deserialize)]
pub struct OidcStartQuery {
    next: Option<String>,
}

pub async fn oidc_start(
    State(state): State<AppState>,
    Query(query): Query<OidcStartQuery>,
) -> Result<Response, ApiError> {
    if !setting_bool(&state.pool, "oidc_enabled").await {
        return Err(ApiError::bad_request("SSO_DISABLED", "OIDC is not enabled"));
    }
    let Some(issuer) = setting_str(&state.pool, "oidc_issuer").await else {
        return Err(ApiError::bad_request(
            "SSO_DISABLED",
            "OIDC issuer is not set",
        ));
    };
    let Some(client_id) = setting_str(&state.pool, "oidc_client_id").await else {
        return Err(ApiError::bad_request(
            "SSO_DISABLED",
            "OIDC client_id is not set",
        ));
    };

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(ApiError::internal)?;
    let discovery_url = format!(
        "{}/.well-known/openid-configuration",
        issuer.trim_end_matches('/')
    );
    let discovery: Value = client
        .get(discovery_url)
        .send()
        .await
        .map_err(ApiError::internal)?
        .error_for_status()
        .map_err(ApiError::internal)?
        .json()
        .await
        .map_err(ApiError::internal)?;
    let Some(auth_endpoint) = discovery
        .get("authorization_endpoint")
        .and_then(Value::as_str)
    else {
        return Err(ApiError::internal(
            "OIDC discovery: missing authorization_endpoint",
        ));
    };

    let state_token = random_token();
    let next = safe_next(query.next);
    {
        let mut guard = states().lock().unwrap_or_else(|err| err.into_inner());
        guard.retain(|_, entry| entry.expires_at > Instant::now());
        guard.insert(
            state_token.clone(),
            OidcStateEntry {
                expires_at: Instant::now() + Duration::from_secs(600),
                next,
            },
        );
    }

    let redirect_uri = format!(
        "{}/api/v1/auth/oidc/callback",
        state.config.public_base_url.trim_end_matches('/')
    );
    let mut url = Url::parse(auth_endpoint).map_err(ApiError::internal)?;
    {
        let mut pairs = url.query_pairs_mut();
        pairs.append_pair("response_type", "code");
        pairs.append_pair("client_id", &client_id);
        pairs.append_pair("redirect_uri", &redirect_uri);
        pairs.append_pair("scope", "openid email profile");
        pairs.append_pair("state", &state_token);
    }

    Response::builder()
        .status(StatusCode::FOUND)
        .header(header::LOCATION, url.as_str())
        .body(Body::empty())
        .map_err(ApiError::internal)
}

#[derive(Deserialize)]
pub struct OidcCallbackQuery {
    code: Option<String>,
    state: Option<String>,
}

async fn oidc_redirect_with_cookie(
    next: &str,
    token: &str,
    secure: bool,
) -> Result<Response, ApiError> {
    let cookie = session_cookie(token, secure);
    Response::builder()
        .status(StatusCode::FOUND)
        .header(header::LOCATION, next)
        .header(
            header::SET_COOKIE,
            HeaderValue::from_str(&cookie).map_err(ApiError::internal)?,
        )
        .body(Body::empty())
        .map_err(ApiError::internal)
}

pub async fn oidc_callback(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<OidcCallbackQuery>,
) -> Result<Response, ApiError> {
    let Some(code) = query.code.filter(|value| !value.is_empty()) else {
        return Err(ApiError::bad_request(
            "SSO_ERROR",
            "Missing authorization code",
        ));
    };
    let Some(state_token) = query.state.filter(|value| !value.is_empty()) else {
        return Err(ApiError::bad_request("SSO_ERROR", "Missing state"));
    };
    let entry = {
        let mut guard = states().lock().unwrap_or_else(|err| err.into_inner());
        guard.remove(&state_token)
    };
    let Some(entry) = entry.filter(|entry| entry.expires_at > Instant::now()) else {
        return Err(ApiError::bad_request(
            "SSO_ERROR",
            "Invalid or expired state",
        ));
    };

    let Some(issuer) = setting_str(&state.pool, "oidc_issuer").await else {
        return Err(ApiError::bad_request(
            "SSO_DISABLED",
            "OIDC issuer is not set",
        ));
    };
    let Some(client_id) = setting_str(&state.pool, "oidc_client_id").await else {
        return Err(ApiError::bad_request(
            "SSO_DISABLED",
            "OIDC client_id is not set",
        ));
    };
    let client_secret = setting_str(&state.pool, "oidc_client_secret")
        .await
        .unwrap_or_default();
    let redirect_uri = format!(
        "{}/api/v1/auth/oidc/callback",
        state.config.public_base_url.trim_end_matches('/')
    );

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(ApiError::internal)?;
    let discovery: Value = client
        .get(format!(
            "{}/.well-known/openid-configuration",
            issuer.trim_end_matches('/')
        ))
        .send()
        .await
        .map_err(ApiError::internal)?
        .error_for_status()
        .map_err(ApiError::internal)?
        .json()
        .await
        .map_err(ApiError::internal)?;
    let Some(token_endpoint) = discovery.get("token_endpoint").and_then(Value::as_str) else {
        return Err(ApiError::internal("OIDC discovery: missing token_endpoint"));
    };

    let mut form = vec![
        ("grant_type", "authorization_code".to_string()),
        ("code", code),
        ("redirect_uri", redirect_uri),
        ("client_id", client_id.clone()),
    ];
    if !client_secret.is_empty() {
        form.push(("client_secret", client_secret));
    }
    let token_response: Value = client
        .post(token_endpoint)
        .form(&form)
        .send()
        .await
        .map_err(ApiError::internal)?
        .error_for_status()
        .map_err(ApiError::internal)?
        .json()
        .await
        .map_err(ApiError::internal)?;
    let Some(access_token) = token_response.get("access_token").and_then(Value::as_str) else {
        return Err(ApiError::bad_request(
            "SSO_ERROR",
            "No access_token in OIDC response",
        ));
    };
    let Some(userinfo_endpoint) = discovery.get("userinfo_endpoint").and_then(Value::as_str) else {
        return Err(ApiError::internal(
            "OIDC discovery: missing userinfo_endpoint",
        ));
    };
    let userinfo: Value = client
        .get(userinfo_endpoint)
        .bearer_auth(access_token)
        .send()
        .await
        .map_err(ApiError::internal)?
        .error_for_status()
        .map_err(ApiError::internal)?
        .json()
        .await
        .map_err(ApiError::internal)?;
    let email = userinfo
        .get("email")
        .and_then(Value::as_str)
        .or_else(|| userinfo.get("preferred_username").and_then(Value::as_str))
        .map(|value| value.trim().to_lowercase())
        .filter(|value| value.contains('@'))
        .ok_or_else(|| ApiError::bad_request("SSO_ERROR", "OIDC userinfo has no email"))?;
    let full_name = userinfo
        .get("name")
        .and_then(Value::as_str)
        .map(ToString::to_string);

    let user_id = find_or_create_sso_user(
        &state,
        &email,
        full_name,
        setting_str(&state.pool, "oidc_default_role")
            .await
            .unwrap_or_else(|| "readonly".to_string()),
    )
    .await?;

    let ip = client_ip(&headers);
    let agent = user_agent(&headers);
    let (token, _csrf_token) = create_session(&state.pool, user_id, Some(&ip), agent.as_deref())
        .await
        .map_err(ApiError::internal)?;
    sqlx::query(
        "INSERT INTO events (id, entity_type, entity_id, event_type, actor_id, payload)
         VALUES ($1, 'user', $2, 'sso_login', $2, '{}'::jsonb)",
    )
    .bind(Uuid::now_v7())
    .bind(user_id)
    .execute(&state.pool)
    .await
    .map_err(ApiError::internal)?;

    let next = if entry.next == "/" {
        "/".to_string()
    } else {
        format!(
            "{}{}",
            state.config.public_base_url.trim_end_matches('/'),
            entry.next
        )
    };
    let location = if entry.next == "/" {
        format!("{}/", state.config.public_base_url.trim_end_matches('/'))
    } else {
        next
    };
    oidc_redirect_with_cookie(&location, &token, state.config.cookie_secure()).await
}

async fn find_or_create_sso_user(
    state: &AppState,
    email: &str,
    full_name: Option<String>,
    default_role: String,
) -> Result<Uuid, ApiError> {
    let row = sqlx::query("SELECT id, is_active FROM users WHERE lower(email) = lower($1)")
        .bind(email)
        .fetch_optional(&state.pool)
        .await
        .map_err(ApiError::internal)?;
    if let Some(row) = row {
        use sqlx::Row;
        let active: bool = row.try_get("is_active").map_err(ApiError::internal)?;
        if !active {
            return Err(ApiError::forbidden());
        }
        return row.try_get("id").map_err(ApiError::internal);
    }
    let role = if default_role == "employee" {
        "employee"
    } else {
        "readonly"
    };
    let password_hash = hash_password(&random_token()).map_err(ApiError::internal)?;
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO users (id, email, password_hash, full_name, role) VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(id)
    .bind(email)
    .bind(&password_hash)
    .bind(full_name)
    .bind(role)
    .execute(&state.pool)
    .await
    .map_err(ApiError::internal)?;
    Ok(id)
}

pub async fn ldap_authenticate(
    state: &AppState,
    email: &str,
    password: &str,
) -> Result<Option<Uuid>, ApiError> {
    if !setting_bool(&state.pool, "ldap_enabled").await {
        return Ok(None);
    }
    let Some(url) = setting_str(&state.pool, "ldap_url").await else {
        return Ok(None);
    };
    let base_dn = setting_str(&state.pool, "ldap_base_dn")
        .await
        .unwrap_or_default();
    let template = setting_str(&state.pool, "ldap_user_dn_template")
        .await
        .unwrap_or_else(|| format!("uid={{email}},{base_dn}"));
    let bind_dn = template
        .replace("{email}", email)
        .replace("{base_dn}", &base_dn);
    let password_owned = password.to_string();
    let bind_ok = tokio::task::spawn_blocking(move || {
        let mut ldap = match ldap3::LdapConn::new(&url) {
            Ok(ldap) => ldap,
            Err(_) => return false,
        };
        let ok = ldap
            .simple_bind(&bind_dn, &password_owned)
            .and_then(|result| result.success())
            .is_ok();
        let _ = ldap.unbind();
        ok
    })
    .await
    .unwrap_or(false);
    if !bind_ok {
        return Ok(None);
    }
    let default_role = setting_str(&state.pool, "ldap_default_role")
        .await
        .unwrap_or_else(|| "readonly".to_string());
    let user_id = find_or_create_sso_user(state, email, None, default_role).await?;
    Ok(Some(user_id))
}
