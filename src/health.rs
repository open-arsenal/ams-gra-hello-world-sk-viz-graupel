//! HTTP health and readiness endpoints for operations.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::get;
use axum::{Json, Router};
use metrics_exporter_prometheus::PrometheusHandle;
use serde_json::json;

/// Execute a fast, standalone HTTP GET against the local `/health` endpoint.
///
/// This avoids spinning up the Tokio runtime or initializing complex
/// dependencies to verify container health. Returns `Ok` if a 200 is
/// received, otherwise returns an error describing the failure.
pub fn run_health_check(port: u16) -> anyhow::Result<()> {
    use std::io::{Read, Write};
    use std::time::Duration;

    let mut stream = std::net::TcpStream::connect(format!("127.0.0.1:{port}"))
        .map_err(|e| anyhow::anyhow!("connection failed: {e}"))?;
    stream
        .set_read_timeout(Some(Duration::from_secs(2)))
        .map_err(|e| anyhow::anyhow!("set read timeout failed: {e}"))?;
    stream
        .set_write_timeout(Some(Duration::from_secs(2)))
        .map_err(|e| anyhow::anyhow!("set write timeout failed: {e}"))?;

    stream
        .write_all(b"GET /health HTTP/1.0\r\nHost: localhost\r\n\r\n")
        .map_err(|e| anyhow::anyhow!("write failed: {e}"))?;

    let mut response = String::new();
    stream
        .read_to_string(&mut response)
        .map_err(|e| anyhow::anyhow!("read failed: {e}"))?;

    if response.starts_with("HTTP/1.0 200") || response.starts_with("HTTP/1.1 200") {
        Ok(())
    } else {
        anyhow::bail!(
            "unhealthy response: {}",
            response.lines().next().unwrap_or("")
        )
    }
}

/// Shared health endpoint state.
#[derive(Clone)]
pub struct HealthState {
    ready: Arc<AtomicBool>,
    started_at: Instant,
    metrics_handle: Option<PrometheusHandle>,
}

impl HealthState {
    /// Create health endpoint state from a readiness flag.
    pub fn new(ready: Arc<AtomicBool>, metrics_handle: Option<PrometheusHandle>) -> Self {
        Self {
            ready,
            started_at: Instant::now(),
            metrics_handle,
        }
    }
}

/// Build the health router with liveness, readiness, and status endpoints.
pub fn router(state: HealthState) -> Router {
    let mut router = Router::new()
        .route("/health", get(health))
        .route("/ready", get(ready))
        .route("/status", get(status));

    if state.metrics_handle.is_some() {
        router = router.route("/metrics", get(metrics));
    }

    router.with_state(state)
}

async fn health() -> Json<serde_json::Value> {
    Json(json!({"status": "ok"}))
}

async fn metrics(State(state): State<HealthState>) -> impl IntoResponse {
    let rendered = state.metrics_handle.as_ref().map_or_else(
        String::new,
        metrics_exporter_prometheus::PrometheusHandle::render,
    );

    (
        [(
            axum::http::header::CONTENT_TYPE,
            "text/plain; version=0.0.4",
        )],
        rendered,
    )
}

async fn ready(State(state): State<HealthState>) -> StatusCode {
    if state.ready.load(Ordering::Relaxed) {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    }
}

async fn status(State(state): State<HealthState>) -> Json<serde_json::Value> {
    Json(json!({
        "status": if state.ready.load(Ordering::Relaxed) { "ready" } else { "starting_or_stopping" },
        "version": env!("CARGO_PKG_VERSION"),
        "uptime_seconds": state.started_at.elapsed().as_secs()
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;

    #[tokio::test]
    async fn test_run_health_check_success() {
        let ready = Arc::new(AtomicBool::new(true));
        let state = HealthState::new(Arc::clone(&ready), None);
        let app = router(state);

        let addr = "127.0.0.1:0".parse().unwrap();
        let socket = tokio::net::TcpSocket::new_v4().unwrap();
        socket.set_reuseaddr(true).unwrap();
        socket.bind(addr).unwrap();
        let listener = socket.listen(1024).unwrap();
        let port = listener.local_addr().unwrap().port();

        let handle = tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });

        let mut success = false;
        for _ in 0..10 {
            if tokio::task::spawn_blocking(move || run_health_check(port))
                .await
                .unwrap()
                .is_ok()
            {
                success = true;
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        assert!(success, "health check should eventually succeed");

        handle.abort();
    }

    #[tokio::test]
    async fn test_run_health_check_failure() {
        // Find a free port but don't bind a server to it
        let addr = "127.0.0.1:0".parse().unwrap();
        let socket = tokio::net::TcpSocket::new_v4().unwrap();
        socket.set_reuseaddr(true).unwrap();
        socket.bind(addr).unwrap();
        let listener = socket.listen(1024).unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener); // Close it so nothing is listening

        let result = run_health_check(port);
        assert!(
            result.is_err(),
            "health check should fail when no server is listening"
        );
    }

    #[tokio::test]
    async fn test_ready_handler() {
        let ready_flag = Arc::new(AtomicBool::new(false));
        let state = HealthState::new(Arc::clone(&ready_flag), None);

        // Initially not ready
        assert_eq!(
            ready(State(state.clone())).await,
            StatusCode::SERVICE_UNAVAILABLE
        );

        // Mark ready
        ready_flag.store(true, Ordering::Relaxed);
        assert_eq!(ready(State(state)).await, StatusCode::OK);
    }

    #[tokio::test]
    async fn test_status_handler() {
        let ready_flag = Arc::new(AtomicBool::new(false));
        let state = HealthState::new(Arc::clone(&ready_flag), None);

        let response = status(State(state.clone())).await;
        assert_eq!(response.0["status"], "starting_or_stopping");
        assert_eq!(response.0["version"], env!("CARGO_PKG_VERSION"));

        ready_flag.store(true, Ordering::Relaxed);
        let response2 = status(State(state)).await;
        assert_eq!(response2.0["status"], "ready");
    }

    #[tokio::test]
    async fn test_metrics_handler_with_handle() {
        let builder = metrics_exporter_prometheus::PrometheusBuilder::new();
        let recorder = builder.build_recorder();
        let handle = recorder.handle();

        let ready_flag = Arc::new(AtomicBool::new(false));
        let state = HealthState::new(Arc::clone(&ready_flag), Some(handle));

        let response = metrics(State(state)).await.into_response();
        assert_eq!(response.status(), StatusCode::OK);

        let headers = response.headers();
        assert_eq!(
            headers.get("content-type").unwrap(),
            "text/plain; version=0.0.4"
        );
    }

    #[tokio::test]
    async fn test_metrics_handler_without_handle() {
        let ready_flag = Arc::new(AtomicBool::new(false));
        let state = HealthState::new(Arc::clone(&ready_flag), None);

        let response = metrics(State(state)).await.into_response();
        assert_eq!(response.status(), StatusCode::OK);

        let headers = response.headers();
        assert_eq!(
            headers.get("content-type").unwrap(),
            "text/plain; version=0.0.4"
        );
    }
}
