use serde_json::json;
use uuid::Uuid;

/// Minimal Sentry store-API integration used when SENTRY_DSN is configured.
/// Failures are logged and never affect HTTP responses.
pub async fn capture_error(dsn: &str, request_id: &str, method: &str, path: &str, status: u16) {
    let Some((scheme, rest)) = dsn.split_once("://") else {
        tracing::warn!("invalid SENTRY_DSN: missing scheme");
        return;
    };
    let Some((key, host_project)) = rest.split_once('@') else {
        tracing::warn!("invalid SENTRY_DSN: missing public key");
        return;
    };
    let Some((host, project_id)) = host_project.rsplit_once('/') else {
        tracing::warn!("invalid SENTRY_DSN: missing project id");
        return;
    };
    if key.is_empty() || host.is_empty() || project_id.is_empty() {
        return;
    }
    let base = format!("{scheme}://{host}");
    let url = format!("{base}/api/{project_id}/store/");
    let auth = format!("Sentry sentry_version=7, sentry_client=tapiora/backend, sentry_key={key}");
    let event = json!({
        "event_id": Uuid::now_v7().simple().to_string(),
        "timestamp": chrono::Utc::now().to_rfc3339(),
        "platform": "native",
        "level": "error",
        "logger": "tapiora-backend",
        "message": {
            "formatted": format!("HTTP {status} on {method} {path} (request_id={request_id})")
        },
        "tags": {
            "request_id": request_id,
            "method": method,
            "status": status.to_string(),
        },
        "extra": {
            "path": path,
        }
    });
    let client = match reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(5))
        .build()
    {
        Ok(client) => client,
        Err(_) => return,
    };
    if let Err(err) = client
        .post(&url)
        .header("X-Sentry-Auth", auth)
        .json(&event)
        .send()
        .await
    {
        tracing::warn!(error = %err, "failed to send error to Sentry");
    }
}
