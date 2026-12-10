//! Integration tests for config behavior.

use std::path::PathBuf;

use graupel::config::GraupelConfig;

#[test]
fn config_defaults_registry_timeout_to_30_seconds() {
    let config_toml = r#"
[dis]
multicast_addr = "239.1.2.3"
port = 3000
exercise_id = 1

[websocket]
address = "0.0.0.0"
port = 8765

[la-cal]
ws_url = "ws://127.0.0.1:21402"
service_id = "graupel"
"#;

    let config: GraupelConfig = toml::from_str(config_toml).expect("parse GraupelConfig from TOML");

    assert_eq!(config.la_cal.ws_url, "ws://127.0.0.1:21402");
    assert_eq!(config.la_cal.service_id, "graupel");
    assert_eq!(config.la_cal.service_status_interval_secs, 5);
    assert_eq!(config.registry.reap_timeout_secs, 30);
    assert!(config.health.enabled);
    assert_eq!(config.health.address, "127.0.0.1");
    assert_eq!(config.health.port, None);
    assert_eq!(config.websocket.channel_capacity, 32768);
    assert_eq!(config.log_format, "text");
    assert_eq!(config.identity.system_name, "supercell");
    assert_eq!(
        config.identity.subsystem_name,
        "supercell.subsystem.graupel"
    );
    assert!(config.identity.namespace_uuid.is_none());
    assert!(config.identity.system_uuid.is_none());
    assert!(config.identity.subsystem_uuid.is_none());
}

#[test]
fn from_file_rejects_invalid_log_format() {
    let config_toml = r#"
log_format = "yaml"

[dis]
multicast_addr = "239.1.2.3"
port = 3000
exercise_id = 1

[websocket]
address = "0.0.0.0"
port = 8765

[la-cal]
ws_url = "ws://127.0.0.1:21402"
service_id = "graupel"
"#;

    let load_result = load_temp_config(config_toml);

    assert!(
        load_result.is_err(),
        "invalid log_format should fail validation"
    );
}

#[test]
fn from_file_parses_json_log_format() {
    let config_toml = r#"
log_format = "json"

[dis]
multicast_addr = "239.1.2.3"
port = 3000
exercise_id = 1

[websocket]
address = "0.0.0.0"
port = 8765

[la-cal]
ws_url = "ws://127.0.0.1:21402"
service_id = "graupel"
"#;

    let load_result = load_temp_config(config_toml);

    assert_eq!(load_result.unwrap().log_format, "json");
}

#[test]
fn from_file_rejects_out_of_range_exercise_id() {
    let config_toml = r#"
[dis]
multicast_addr = "239.1.2.3"
port = 3000
exercise_id = 256

[websocket]
address = "0.0.0.0"
port = 8765

[la-cal]
ws_url = "ws://127.0.0.1:21402"
service_id = "graupel"

[registry]
reap_timeout_secs = 30
"#;

    let load_result = load_temp_config(config_toml);

    assert!(
        load_result.is_err(),
        "exercise_id above u8::MAX should fail validation"
    );
}

#[test]
fn from_file_rejects_zero_reap_timeout() {
    let config_toml = r#"
[dis]
multicast_addr = "239.1.2.3"
port = 3000
exercise_id = 1

[websocket]
address = "0.0.0.0"
port = 8765

[la-cal]
ws_url = "ws://127.0.0.1:21402"
service_id = "graupel"

[registry]
reap_timeout_secs = 0
"#;

    let load_result = load_temp_config(config_toml);

    assert!(
        load_result.is_err(),
        "reap_timeout_secs=0 should fail validation"
    );
}

#[test]
fn from_file_rejects_reap_timeout_above_3600() {
    let config_toml = r#"
[dis]
multicast_addr = "239.1.2.3"
port = 3000
exercise_id = 1

[websocket]
address = "0.0.0.0"
port = 8765

[la-cal]
ws_url = "ws://127.0.0.1:21402"
service_id = "graupel"

[registry]
reap_timeout_secs = 3601
"#;

    let load_result = load_temp_config(config_toml);

    assert!(
        load_result.is_err(),
        "reap_timeout_secs above 3600 should fail validation"
    );
}

#[test]
fn from_file_rejects_zero_channel_capacity() {
    let config_toml = r#"
[dis]
multicast_addr = "239.1.2.3"
port = 3000
exercise_id = 1

[websocket]
address = "0.0.0.0"
port = 8765
channel_capacity = 0

[la-cal]
ws_url = "ws://127.0.0.1:21402"
service_id = "graupel"
"#;

    let load_result = load_temp_config(config_toml);

    assert!(
        load_result.is_err(),
        "channel_capacity=0 should fail validation"
    );
}

#[test]
fn from_file_rejects_missing_la_cal_section() {
    let config_toml = r#"
[dis]
multicast_addr = "239.1.2.3"
port = 3000
exercise_id = 1

[websocket]
address = "0.0.0.0"
port = 8765
"#;

    let load_result = load_temp_config(config_toml);

    assert!(
        load_result.is_err(),
        "missing required [la-cal] section should fail parsing"
    );
}

#[test]
fn from_file_rejects_invalid_la_cal_ws_url() {
    let config_toml = r#"
[dis]
multicast_addr = "239.1.2.3"
port = 3000
exercise_id = 1

[websocket]
address = "0.0.0.0"
port = 8765

[la-cal]
ws_url = "not a websocket url"
service_id = "graupel"
"#;

    let load_result = load_temp_config(config_toml);

    assert!(
        load_result.is_err(),
        "invalid la-cal.ws_url should fail validation"
    );
}

#[test]
fn from_file_rejects_unsupported_la_cal_ws_url_schemes() {
    for ws_url in ["http://127.0.0.1:21402", "wss://127.0.0.1:21402"] {
        let config_toml = format!(
            r#"
[dis]
multicast_addr = "239.1.2.3"
port = 3000
exercise_id = 1

[websocket]
address = "0.0.0.0"
port = 8765

[la-cal]
ws_url = "{ws_url}"
service_id = "graupel"
"#
        );

        let load_result = load_temp_config(&config_toml);

        assert!(
            load_result.is_err(),
            "unsupported la-cal.ws_url scheme should fail validation: {ws_url}"
        );
    }
}

#[test]
fn from_file_rejects_zero_service_status_interval() {
    let config_toml = r#"
[dis]
multicast_addr = "239.1.2.3"
port = 3000
exercise_id = 1

[websocket]
address = "0.0.0.0"
port = 8765

[la-cal]
ws_url = "ws://127.0.0.1:21402"
service_id = "graupel"
service_status_interval_secs = 0
"#;

    let load_result = load_temp_config(config_toml);

    assert!(
        load_result.is_err(),
        "service_status_interval_secs=0 should fail validation"
    );
}

#[test]
fn from_file_rejects_invalid_la_cal_service_id() {
    let config_toml = r#"
[dis]
multicast_addr = "239.1.2.3"
port = 3000
exercise_id = 1

[websocket]
address = "0.0.0.0"
port = 8765

[la-cal]
ws_url = "ws://127.0.0.1:21402"
service_id = "bad service"
"#;

    let load_result = load_temp_config(config_toml);

    assert!(
        load_result.is_err(),
        "invalid la-cal.service_id should fail validation"
    );
}

#[test]
fn from_file_parses_la_cal_subscriptions() {
    let config_toml = r#"
[dis]
multicast_addr = "239.1.2.3"
port = 3000
exercise_id = 1

[websocket]
address = "0.0.0.0"
port = 8765

[la-cal]
ws_url = "ws://127.0.0.1:21402"
service_id = "graupel"
subscriptions = [
    { sid = "s1", message_name = "PositionReport", topic = "mission.position-report" },
    { sid = "s2", message_name = "SystemStatus", topic = "mission.system-status" }
]
"#;

    let load_result = load_temp_config(config_toml).expect("should parse valid subscriptions");

    assert_eq!(load_result.la_cal.subscriptions.len(), 2);

    assert_eq!(load_result.la_cal.subscriptions[0].sid, "s1");
    assert_eq!(
        load_result.la_cal.subscriptions[0].message_name,
        "PositionReport"
    );
    assert_eq!(
        load_result.la_cal.subscriptions[0].topic,
        "mission.position-report"
    );

    assert_eq!(load_result.la_cal.subscriptions[1].sid, "s2");
    assert_eq!(
        load_result.la_cal.subscriptions[1].message_name,
        "SystemStatus"
    );
    assert_eq!(
        load_result.la_cal.subscriptions[1].topic,
        "mission.system-status"
    );
}

#[test]
fn from_file_rejects_invalid_namespace_uuid() {
    let config_toml = r#"
[identity]
namespace_uuid = "not-a-uuid"

[dis]
multicast_addr = "239.1.2.3"
port = 3000
exercise_id = 1

[websocket]
address = "0.0.0.0"
port = 8765

[la-cal]
ws_url = "ws://127.0.0.1:21402"
service_id = "graupel"
"#;

    let load_result = load_temp_config(config_toml);

    assert!(
        load_result.is_err(),
        "invalid namespace_uuid should fail validation"
    );
}

#[test]
fn from_file_rejects_invalid_system_uuid() {
    let config_toml = r#"
[identity]
system_uuid = "not-a-uuid"

[dis]
multicast_addr = "239.1.2.3"
port = 3000
exercise_id = 1

[websocket]
address = "0.0.0.0"
port = 8765

[la-cal]
ws_url = "ws://127.0.0.1:21402"
service_id = "graupel"
"#;

    let load_result = load_temp_config(config_toml);

    assert!(
        load_result.is_err(),
        "invalid system_uuid should fail validation"
    );
}

#[test]
fn from_file_rejects_invalid_subsystem_uuid() {
    let config_toml = r#"
[identity]
subsystem_uuid = "not-a-uuid"

[dis]
multicast_addr = "239.1.2.3"
port = 3000
exercise_id = 1

[websocket]
address = "0.0.0.0"
port = 8765

[la-cal]
ws_url = "ws://127.0.0.1:21402"
service_id = "graupel"
"#;

    let load_result = load_temp_config(config_toml);

    assert!(
        load_result.is_err(),
        "invalid subsystem_uuid should fail validation"
    );
}

fn load_temp_config(config_toml: &str) -> anyhow::Result<GraupelConfig> {
    let temp_dir = std::env::temp_dir();
    let file_name = format!(
        "graupel-config-{}-{}.toml",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock should be after UNIX_EPOCH")
            .as_nanos()
    );
    let path: PathBuf = temp_dir.join(file_name);

    std::fs::write(&path, config_toml).expect("write temp config");
    let load_result = GraupelConfig::from_file(&path);
    std::fs::remove_file(&path).expect("remove temp config");

    load_result
}
