//! Integration tests for CLI behavior.

use std::path::{Path, PathBuf};
use std::process::Command;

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
