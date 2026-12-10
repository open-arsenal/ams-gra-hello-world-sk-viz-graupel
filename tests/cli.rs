//! Integration tests for CLI behavior.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;

/// Resolve the graupel binary path in test environments.
fn graupel_bin() -> PathBuf {
    if let Some(path) = option_env!("CARGO_BIN_EXE_graupel") {
        let candidate = PathBuf::from(path);
        if !path.is_empty() && candidate.exists() {
            return candidate;
        }
    }

    if let Ok(path) = std::env::var("CARGO_BIN_EXE_graupel") {
        let candidate = PathBuf::from(path);
        if candidate.exists() {
            return candidate;
        }
    }

    let mut fallback = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join("debug");
    if cfg!(windows) {
        fallback.push("graupel.exe");
    } else {
        fallback.push("graupel");
    }

    if fallback.exists() {
        return fallback;
    }

    panic!("failed to locate graupel binary for CLI integration tests");
}

#[test]
fn help_long_flag_exits_zero_and_prints_usage() {
    let output = Command::new(graupel_bin())
        .arg("--help")
        .output()
        .expect("run graupel --help");

    assert_eq!(output.status.code(), Some(0));
    let stdout = String::from_utf8(output.stdout).expect("help output is utf8");
    assert!(stdout.contains("Usage: graupel --config <path>"));
    assert!(stdout.contains("--help"));
}

#[test]
fn health_check_runs_without_a_runtime() {
    // Tokio rejects zero workers. The blocking health helper should still run
    // and report its own connection error: port zero has no listening service.
    let result = Command::new(graupel_bin())
        .env("TOKIO_WORKER_THREADS", "0")
        .env("GRAUPEL_HEALTH_PORT", "0")
        .arg("--health-check")
        .output()
        .expect("run graupel --health-check");

    assert_eq!(result.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&result.stderr);
    assert!(
        stderr.contains("health check failed: connection failed"),
        "unexpected stderr: {stderr}"
    );
}

#[test]
fn health_check_succeeds_without_a_runtime() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback health responder");
    let port = listener.local_addr().expect("local addr").port();

    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept health check");
        let mut req = [0_u8; 256];
        let _ = stream.read(&mut req);
        stream
            .write_all(
                b"HTTP/1.0 200 OK\r\nContent-Type: application/json\r\n\r\n{\"status\":\"ok\"}",
            )
            .expect("write health response");
    });

    let result = Command::new(graupel_bin())
        .env("TOKIO_WORKER_THREADS", "0")
        .env("GRAUPEL_HEALTH_PORT", port.to_string())
        .arg("--health-check")
        .output()
        .expect("run graupel --health-check");

    server.join().expect("health responder thread");
    assert_eq!(
        result.status.code(),
        Some(0),
        "expected exit 0, stderr: {}",
        String::from_utf8_lossy(&result.stderr)
    );
}

#[test]
fn help_short_flag_exits_zero_and_prints_usage() {
    let output = Command::new(graupel_bin())
        .arg("-h")
        .output()
        .expect("run graupel -h");

    assert_eq!(output.status.code(), Some(0));
    let stdout = String::from_utf8(output.stdout).expect("help output is utf8");
    assert!(stdout.contains("Usage: graupel --config <path>"));
    assert!(stdout.contains("-h, --help"));
}

#[test]
fn missing_config_exits_one_and_prints_usage_to_stderr() {
    let output = Command::new(graupel_bin())
        .output()
        .expect("run graupel without args");

    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8(output.stderr).expect("error output is utf8");
    assert!(stderr.contains("Usage: graupel --config <path>"));
}
