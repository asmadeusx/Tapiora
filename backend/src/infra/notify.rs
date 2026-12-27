use serde_json::{Value, json};
use sqlx::PgPool;

async fn setting_string(pool: &PgPool, key: &str) -> Option<String> {
    let value: Option<String> =
        sqlx::query_scalar("SELECT value #>> '{}' FROM settings WHERE key = $1")
            .bind(key)
            .fetch_optional(pool)
            .await
            .ok()
            .flatten();
    value
        .map(|text| text.trim().to_string())
        .filter(|text| !text.is_empty())
}

/// Sends an integration notification to configured webhook and/or Telegram chat.
/// Failures are logged and never break the main operation.
pub async fn dispatch_event(pool: &PgPool, event_type: &str, payload: Value) {
    let webhook_url = setting_string(pool, "notify_webhook_url").await;
    let telegram_token = setting_string(pool, "notify_telegram_bot_token").await;
    let telegram_chat = setting_string(pool, "notify_telegram_chat_id").await;

    let text = format!(
        "Tapiora: {} — {}",
        event_type,
        payload
            .get("name")
            .or_else(|| payload.get("short_code"))
            .and_then(Value::as_str)
            .unwrap_or("event")
    );

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(8))
        .build();

    if let Ok(client) = client {
        if let Some(url) = webhook_url {
            let body = json!({
                "source": "tapiora",
                "event": event_type,
                "data": payload,
                "text": text,
            });
            if let Err(err) = client.post(&url).json(&body).send().await {
                tracing::warn!(error = %err, "webhook notification failed");
            }
        }
        if let (Some(token), Some(chat_id)) = (telegram_token, telegram_chat) {
            let url = format!("https://api.telegram.org/bot{token}/sendMessage");
            if let Err(err) = client
                .post(&url)
                .json(&json!({ "chat_id": chat_id, "text": text }))
                .send()
                .await
            {
                tracing::warn!(error = %err, "telegram notification failed");
            }
        }
    }
}
