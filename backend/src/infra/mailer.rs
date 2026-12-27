use std::collections::HashMap;
use std::time::Duration;

use chrono::Utc;
use lettre::{
    AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor, message::Mailbox,
    transport::smtp::authentication::Credentials,
};
use serde_json::json;
use sqlx::{PgPool, Row};
use uuid::Uuid;

const POLL_INTERVAL: Duration = Duration::from_secs(10);
const MAX_ATTEMPTS: i32 = 5;
const BATCH_SIZE: i64 = 20;

pub fn render_email_html(title: &str, body_text: &str) -> String {
    let escaped = body_text
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('\n', "<br>");
    format!(
        "<div style=\"font-family:system-ui,Arial,sans-serif;background:#070b18;color:#eef2ff;padding:24px;\">\
         <div style=\"max-width:600px;margin:0 auto;background:#111a33;border:1px solid #2b3757;border-radius:14px;padding:22px;\">\
         <h2 style=\"margin:0 0 14px;color:#8ea2ff;\">{title}</h2>\
         <div style=\"line-height:1.6;font-size:14px;\">{escaped}</div>\
         <p style=\"margin-top:18px;color:#9aa8c7;font-size:12px;\">Tapiora — IT asset management</p>\
         </div></div>"
    )
}

pub async fn run_worker(pool: PgPool) {
    tracing::info!("email outbox worker started");
    loop {
        if let Err(err) = maybe_enqueue_warranty_digest(&pool).await {
            tracing::error!(error = %err, "warranty digest check failed");
        }
        if let Err(err) = maybe_enqueue_scheduled_report(&pool).await {
            tracing::error!(error = %err, "scheduled report check failed");
        }
        if let Err(err) = process_batch(&pool).await {
            tracing::error!(error = %err, "email outbox worker iteration failed");
        }
        tokio::time::sleep(POLL_INTERVAL).await;
    }
}

/// Once per day queues a digest of assets with warranty expiring soon to admins
/// when email delivery is enabled.
async fn maybe_enqueue_warranty_digest(pool: &PgPool) -> Result<(), sqlx::Error> {
    let email_enabled: Option<bool> =
        sqlx::query_scalar("SELECT value::text::boolean FROM settings WHERE key = 'email_enabled'")
            .fetch_optional(pool)
            .await?;
    if email_enabled != Some(true) {
        return Ok(());
    }

    let today = Utc::now().format("%Y-%m-%d").to_string();
    let last_sent: Option<String> = sqlx::query_scalar(
        "SELECT value #>> '{}' FROM settings WHERE key = 'last_warranty_notify_date'",
    )
    .fetch_optional(pool)
    .await?;
    if last_sent.as_deref() == Some(today.as_str()) {
        return Ok(());
    }

    let notify_days_value: Option<serde_json::Value> =
        sqlx::query_scalar("SELECT value FROM settings WHERE key = 'warranty_notify_days'")
            .fetch_optional(pool)
            .await?;
    let days = notify_days_value
        .and_then(|value| value.as_array().cloned())
        .and_then(|items| {
            items
                .iter()
                .filter_map(serde_json::Value::as_i64)
                .filter(|days| *days > 0)
                .min()
        })
        .and_then(|days| i32::try_from(days).ok())
        .unwrap_or(30);

    let expiring = sqlx::query(
        "SELECT a.short_code, a.name, l.name AS location_name, a.warranty_until
         FROM assets a
         JOIN locations l ON l.id = a.location_id
         WHERE a.status <> 'written_off'
           AND a.warranty_until IS NOT NULL
           AND a.warranty_until >= CURRENT_DATE
           AND a.warranty_until <= CURRENT_DATE + $1
         ORDER BY a.warranty_until ASC, a.short_code ASC",
    )
    .bind(days)
    .fetch_all(pool)
    .await?;

    let expiring_licenses = sqlx::query(
        "SELECT name, vendor, expires_at FROM licenses
         WHERE is_active = true AND expires_at IS NOT NULL
           AND expires_at >= CURRENT_DATE AND expires_at <= CURRENT_DATE + $1
         ORDER BY expires_at ASC, lower(name) ASC",
    )
    .bind(days)
    .fetch_all(pool)
    .await?;

    if expiring.is_empty() && expiring_licenses.is_empty() {
        save_last_warranty_notify_date(pool, &today).await?;
        return Ok(());
    }

    let admins: Vec<String> = sqlx::query_scalar(
        "SELECT email FROM users WHERE is_active = true AND role = 'admin' AND email IS NOT NULL",
    )
    .fetch_all(pool)
    .await?;
    if admins.is_empty() {
        return Ok(());
    }

    let mut body = format!("Истекающие сроки Tapiora (порог {days} дн.):\n\n");
    if !expiring.is_empty() {
        body.push_str("Активы:\n");
        for row in &expiring {
            let short_code: String = row.try_get("short_code")?;
            let name: String = row.try_get("name")?;
            let location: String = row.try_get("location_name")?;
            let warranty: chrono::NaiveDate = row.try_get("warranty_until")?;
            body.push_str(&format!(
                "- {short_code} · {name} · {location} · гарантия до {}\n",
                warranty.format("%d.%m.%Y")
            ));
        }
    }
    if !expiring_licenses.is_empty() {
        body.push_str("\nЛицензии:\n");
        for row in &expiring_licenses {
            let name: String = row.try_get("name")?;
            let vendor: Option<String> = row.try_get("vendor")?;
            let expires: chrono::NaiveDate = row.try_get("expires_at")?;
            body.push_str(&format!(
                "- {name}{} · до {}\n",
                vendor.map(|v| format!(" ({v})")).unwrap_or_default(),
                expires.format("%d.%m.%Y")
            ));
        }
    }
    body.push_str("\nПроверьте активы и лицензии в Tapiora.\n");

    let total_count = expiring.len() + expiring_licenses.len();
    let subject = format!("Tapiora — истекают гарантии/лицензии ({total_count})");
    let html = render_email_html("Истекающие сроки", &body);
    for admin_email in admins {
        sqlx::query(
            "INSERT INTO email_outbox (id, to_email, subject, body_text, body_html)
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(Uuid::now_v7())
        .bind(&admin_email)
        .bind(&subject)
        .bind(&body)
        .bind(&html)
        .execute(pool)
        .await?;
    }
    crate::infra::notify::dispatch_event(
        pool,
        "warranty.expiring",
        json!({
            "assets": expiring.len(),
            "licenses": expiring_licenses.len(),
            "days": days,
            "message": body,
        }),
    )
    .await;
    save_last_warranty_notify_date(pool, &today).await?;
    Ok(())
}

async fn maybe_enqueue_scheduled_report(pool: &PgPool) -> Result<(), sqlx::Error> {
    let enabled: Option<bool> = sqlx::query_scalar(
        "SELECT (value #>> '{}')::boolean FROM settings WHERE key = 'scheduled_report_enabled'",
    )
    .fetch_optional(pool)
    .await?
    .flatten();
    if enabled != Some(true) {
        return Ok(());
    }
    let email_enabled: Option<bool> =
        sqlx::query_scalar("SELECT value::text::boolean FROM settings WHERE key = 'email_enabled'")
            .fetch_optional(pool)
            .await?;
    if email_enabled != Some(true) {
        return Ok(());
    }
    let period: String = sqlx::query_scalar(
        "SELECT value #>> '{}' FROM settings WHERE key = 'scheduled_report_period'",
    )
    .fetch_optional(pool)
    .await?
    .unwrap_or_else(|| "weekly".to_string());
    let marker = if period == "daily" {
        Utc::now().format("%Y-%m-%d").to_string()
    } else {
        format!("{}", Utc::now().format("%G-W%V"))
    };
    let last: Option<String> = sqlx::query_scalar(
        "SELECT value #>> '{}' FROM settings WHERE key = 'last_scheduled_report_marker'",
    )
    .fetch_optional(pool)
    .await?;
    if last.as_deref() == Some(marker.as_str()) {
        return Ok(());
    }

    let assets_count: i64 = sqlx::query_scalar("SELECT count(*) FROM assets")
        .fetch_one(pool)
        .await?;
    let in_use: i64 = sqlx::query_scalar("SELECT count(*) FROM assets WHERE status = 'in_use'")
        .fetch_one(pool)
        .await?;
    let repair: i64 = sqlx::query_scalar("SELECT count(*) FROM assets WHERE status = 'repair'")
        .fetch_one(pool)
        .await?;
    let warranty: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM assets WHERE warranty_until BETWEEN CURRENT_DATE AND CURRENT_DATE + 30",
    )
    .fetch_one(pool)
    .await?;
    let licenses: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM licenses WHERE is_active = true AND expires_at BETWEEN CURRENT_DATE AND CURRENT_DATE + 30",
    )
    .fetch_one(pool)
    .await?;

    let recipients_raw: Option<String> = sqlx::query_scalar(
        "SELECT value #>> '{}' FROM settings WHERE key = 'scheduled_report_recipients'",
    )
    .fetch_optional(pool)
    .await?;
    let mut recipients: Vec<String> = recipients_raw
        .unwrap_or_default()
        .split([';', ',', '\n'])
        .map(str::trim)
        .filter(|email| email.contains('@'))
        .map(ToString::to_string)
        .collect();
    if recipients.is_empty() {
        recipients = sqlx::query_scalar(
            "SELECT email FROM users WHERE is_active = true AND role = 'admin' AND email IS NOT NULL",
        )
        .fetch_all(pool)
        .await?;
    }
    if recipients.is_empty() {
        return Ok(());
    }

    let body = format!(
        "Сводка Tapiora ({}):\n\nВсего активов: {assets_count}\nВ эксплуатации: {in_use}\nВ ремонте: {repair}\nИстекает гарантия (30 дн.): {warranty}\nИстекают лицензии (30 дн.): {licenses}\n",
        if period == "daily" {
            "ежедневно"
        } else {
            "еженедельно"
        }
    );
    let html = render_email_html("Сводка Tapiora", &body);
    for email in recipients {
        sqlx::query(
            "INSERT INTO email_outbox (id, to_email, subject, body_text, body_html)
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(Uuid::now_v7())
        .bind(&email)
        .bind("Tapiora — плановая сводка")
        .bind(&body)
        .bind(&html)
        .execute(pool)
        .await?;
    }
    sqlx::query(
        "INSERT INTO settings (key, value) VALUES ('last_scheduled_report_marker', $1)
         ON CONFLICT (key) DO UPDATE SET value = EXCLUDED.value",
    )
    .bind(json!(marker))
    .execute(pool)
    .await?;
    Ok(())
}

async fn save_last_warranty_notify_date(pool: &PgPool, today: &str) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO settings (key, value) VALUES ('last_warranty_notify_date', $1)
         ON CONFLICT (key) DO UPDATE SET value = EXCLUDED.value",
    )
    .bind(json!(today))
    .execute(pool)
    .await?;
    Ok(())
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
         LIMIT $1",
    )
    .bind(BATCH_SIZE)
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
        tokio::time::sleep(Duration::from_millis(50)).await;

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
