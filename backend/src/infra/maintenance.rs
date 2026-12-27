use std::time::Duration;

use sqlx::PgPool;

const CLEANUP_INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);

pub async fn run_worker(pool: PgPool) {
    tracing::info!("maintenance worker started");
    loop {
        if let Err(err) = cleanup(&pool).await {
            tracing::error!(error = %err, "maintenance cleanup failed");
        }
        tokio::time::sleep(CLEANUP_INTERVAL).await;
    }
}

async fn setting_i64(pool: &PgPool, key: &str, default: i64) -> i64 {
    let value: Option<i64> =
        sqlx::query_scalar("SELECT (value #>> '{}')::bigint FROM settings WHERE key = $1")
            .bind(key)
            .fetch_optional(pool)
            .await
            .ok()
            .flatten();
    value.unwrap_or(default).clamp(0, 36500)
}

async fn cleanup(pool: &PgPool) -> Result<(), sqlx::Error> {
    let sessions = sqlx::query("DELETE FROM sessions WHERE expires_at < now()")
        .execute(pool)
        .await?
        .rows_affected();
    let resets = sqlx::query(
        "DELETE FROM password_resets
         WHERE expires_at < now() - interval '7 days' OR used_at < now() - interval '30 days'",
    )
    .execute(pool)
    .await?
    .rows_affected();

    let email_days = setting_i64(pool, "email_outbox_retention_days", 90).await;
    let emails = if email_days > 0 {
        sqlx::query(
            "DELETE FROM email_outbox
             WHERE status IN ('sent', 'failed')
               AND created_at < now() - make_interval(days => $1::int)",
        )
        .bind(email_days as i32)
        .execute(pool)
        .await?
        .rows_affected()
    } else {
        0
    };

    let event_days = setting_i64(pool, "events_retention_days", 365).await;
    let events = if event_days > 0 {
        sqlx::query("DELETE FROM events WHERE created_at < now() - make_interval(days => $1::int)")
            .bind(event_days as i32)
            .execute(pool)
            .await?
            .rows_affected()
    } else {
        0
    };

    if sessions + resets + emails + events > 0 {
        tracing::info!(
            sessions,
            resets,
            emails,
            events,
            "maintenance cleanup completed"
        );
    }
    Ok(())
}
