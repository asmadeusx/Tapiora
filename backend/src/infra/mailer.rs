use std::collections::HashMap;
use std::time::Duration;

use lettre::{
    AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor, message::Mailbox,
    transport::smtp::authentication::Credentials,
};
use sqlx::{PgPool, Row};
use uuid::Uuid;

const POLL_INTERVAL: Duration = Duration::from_secs(15);
const MAX_ATTEMPTS: i32 = 5;

pub async fn run_worker(pool: PgPool) {
    tracing::info!("email outbox worker started");
    loop {
        if let Err(err) = process_batch(&pool).await {
            tracing::error!(error = %err, "email outbox worker iteration failed");
        }
        tokio::time::sleep(POLL_INTERVAL).await;
    }
}

async fn load_email_settings(
    pool: &PgPool,
) -> Result<HashMap<String, serde_json::Value>, sqlx::Error> {
    let rows = sqlx::query("SELECT key, value FROM settings WHERE key LIKE 'email_%'")
        .fetch_all(pool)
        .await?;
    let mut map = HashMap::new();
    for row in rows {
        let key: String = row.try_get("key")?;
        let value: serde_json::Value = row.try_get("value")?;
        map.insert(key, value);
    }
    Ok(map)
}

fn setting_str(map: &HashMap<String, serde_json::Value>, key: &str) -> Option<String> {
    map.get(key)
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToString::to_string)
}

fn setting_i32(map: &HashMap<String, serde_json::Value>, key: &str, default: i32) -> i32 {
    map.get(key)
        .and_then(serde_json::Value::as_i64)
        .and_then(|value| i32::try_from(value).ok())
        .unwrap_or(default)
}

async fn process_batch(pool: &PgPool) -> Result<(), sqlx::Error> {
    let settings = load_email_settings(pool).await?;
    let enabled = settings
        .get("email_enabled")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    if !enabled {
        return Ok(());
    }

    let Some(host) = setting_str(&settings, "email_smtp_host") else {
        return Ok(());
    };
    let port = u16::try_from(setting_i32(&settings, "email_smtp_port", 587)).unwrap_or(587);
    let username = setting_str(&settings, "email_smtp_username");
    let password = setting_str(&settings, "email_smtp_password");
    let from_address = setting_str(&settings, "email_from_address")
        .unwrap_or_else(|| "no-reply@tapiora.local".to_string());
    let from_name =
        setting_str(&settings, "email_from_name").unwrap_or_else(|| "Tapiora".to_string());

    let rows = sqlx::query(
        "SELECT id, to_email, subject, body_text, body_html, attempts
         FROM email_outbox
         WHERE status = 'pending'
         ORDER BY created_at ASC
         LIMIT 5",
    )
    .fetch_all(pool)
    .await?;

    if rows.is_empty() {
        return Ok(());
    }

    let transport_builder =
        AsyncSmtpTransport::<Tokio1Executor>::relay(&host).map(|builder| builder.port(port));
    let transport = match transport_builder {
        Ok(builder) => match (username, password) {
            (Some(username), Some(password)) => builder
                .credentials(Credentials::new(username, password))
                .build(),
            _ => builder.build(),
        },
        Err(err) => {
            tracing::error!(error = %err, "invalid SMTP host");
            return Ok(());
        }
    };

    let from_mailbox = format!("{from_name} <{from_address}>")
        .parse::<Mailbox>()
        .unwrap_or_else(|_| Mailbox::new(None, from_address.parse().expect("valid address")));

    for row in rows {
        let id: Uuid = row.try_get("id")?;
        let to_email: String = row.try_get("to_email")?;
        let subject: String = row.try_get("subject")?;
        let body_text: String = row.try_get("body_text")?;
        let body_html: Option<String> = row.try_get("body_html")?;
        let stored_attempts: i32 = row.try_get("attempts")?;
        let attempts = stored_attempts + 1;

        let result = send_one(
            &transport,
            from_mailbox.clone(),
            &to_email,
            &subject,
            &body_text,
            body_html.as_deref(),
        )
        .await;

        match result {
            Ok(()) => {
                sqlx::query(
                    "UPDATE email_outbox
                     SET status = 'sent', attempts = $2, sent_at = now(), last_error = NULL
                     WHERE id = $1",
                )
                .bind(id)
                .bind(attempts)
                .execute(pool)
                .await?;
            }
            Err(err) => {
                let status = if attempts >= MAX_ATTEMPTS {
                    "failed"
                } else {
                    "pending"
                };
                tracing::warn!(email_id = %id, attempts, error = %err, "failed to send email");
                sqlx::query(
                    "UPDATE email_outbox
                     SET status = $2, attempts = $3, last_error = $4
                     WHERE id = $1",
                )
                .bind(id)
                .bind(status)
                .bind(attempts)
                .bind(err)
                .execute(pool)
                .await?;
            }
        }
    }

    Ok(())
}

async fn send_one(
    transport: &AsyncSmtpTransport<Tokio1Executor>,
    from: Mailbox,
    to: &str,
    subject: &str,
    body_text: &str,
    body_html: Option<&str>,
) -> Result<(), String> {
    let to_mailbox = to
        .parse::<Mailbox>()
        .map_err(|err| format!("invalid recipient: {err}"))?;

    let builder = Message::builder()
        .from(from)
        .to(to_mailbox)
        .subject(subject);

    let email = match body_html {
        Some(html) => builder
            .multipart(lettre::message::MultiPart::alternative_plain_html(
                body_text.to_string(),
                html.to_string(),
            ))
            .map_err(|err| err.to_string())?,
        None => builder
            .body(body_text.to_string())
            .map_err(|err| err.to_string())?,
    };

    transport
        .send(email)
        .await
        .map(|_| ())
        .map_err(|err| err.to_string())
}
