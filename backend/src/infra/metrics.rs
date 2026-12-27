use std::collections::BTreeMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

struct Metrics {
    started: Instant,
    started_unix: u64,
    requests_total: u64,
    duration_ms_sum: f64,
    by_method_status: BTreeMap<(String, u16), u64>,
}

fn metrics() -> &'static Mutex<Metrics> {
    static METRICS: OnceLock<Mutex<Metrics>> = OnceLock::new();
    METRICS.get_or_init(|| {
        Mutex::new(Metrics {
            started: Instant::now(),
            started_unix: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0),
            requests_total: 0,
            duration_ms_sum: 0.0,
            by_method_status: BTreeMap::new(),
        })
    })
}

pub fn record_request(method: &str, status: u16, duration: Duration) {
    let mut guard = metrics().lock().unwrap_or_else(|err| err.into_inner());
    guard.requests_total += 1;
    guard.duration_ms_sum += duration.as_secs_f64() * 1000.0;
    *guard
        .by_method_status
        .entry((method.to_string(), status))
        .or_insert(0) += 1;
}

pub fn uptime_seconds() -> u64 {
    let guard = metrics().lock().unwrap_or_else(|err| err.into_inner());
    guard.started.elapsed().as_secs()
}

pub fn started_unix() -> u64 {
    metrics()
        .lock()
        .unwrap_or_else(|err| err.into_inner())
        .started_unix
}

pub fn render_prometheus_http() -> String {
    let guard = metrics().lock().unwrap_or_else(|err| err.into_inner());
    let mut out = String::new();
    out.push_str("# HELP tapiora_http_requests_total Total HTTP requests handled.\n");
    out.push_str("# TYPE tapiora_http_requests_total counter\n");
    for ((method, status), count) in &guard.by_method_status {
        out.push_str(&format!(
            "tapiora_http_requests_total{{method=\"{method}\",status=\"{status}\"}} {count}\n"
        ));
    }
    out.push_str(
        "# HELP tapiora_http_request_duration_seconds_sum Total request duration in seconds.\n",
    );
    out.push_str("# TYPE tapiora_http_request_duration_seconds_sum counter\n");
    out.push_str(&format!(
        "tapiora_http_request_duration_seconds_sum {:.6}\n",
        guard.duration_ms_sum / 1000.0
    ));
    out.push_str("# HELP tapiora_http_request_duration_seconds_count Total timed requests.\n");
    out.push_str("# TYPE tapiora_http_request_duration_seconds_count counter\n");
    out.push_str(&format!(
        "tapiora_http_request_duration_seconds_count {}\n",
        guard.requests_total
    ));
    out
}

pub fn snapshot_json() -> serde_json::Value {
    let guard = metrics().lock().unwrap_or_else(|err| err.into_inner());
    let mut by_status = serde_json::Map::new();
    for ((method, status), count) in &guard.by_method_status {
        let key = format!("{method} {status}");
        by_status.insert(key, serde_json::json!(count));
    }
    serde_json::json!({
        "requests_total": guard.requests_total,
        "duration_ms_sum": guard.duration_ms_sum,
        "by_method_status": by_status,
    })
}
