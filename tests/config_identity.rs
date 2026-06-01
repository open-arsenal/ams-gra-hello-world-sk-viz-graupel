//! Identity configuration tests.

use graupel::config::IdentityConfig;
use uuid::Uuid;

#[test]
fn test_resolve_uuids_uses_env_overrides() {
    let config = IdentityConfig {
        namespace_uuid: Some("11111111-1111-1111-1111-111111111111".to_string()),
        mission_name: Some("config_mission".to_string()),
        ..Default::default()
    };

    let env_ns = Some("22222222-2222-2222-2222-222222222222".to_string());
    let env_mission = Some("env_mission".to_string());

    let (ns_uuid, sys_uuid, sub_uuid, mission_uuid) = config
        .resolve_uuids(env_ns, env_mission)
        .expect("should resolve successfully");

    let expected_ns = Uuid::parse_str("22222222-2222-2222-2222-222222222222").unwrap();
    assert_eq!(ns_uuid, expected_ns);

    let expected_sys = Uuid::new_v5(&expected_ns, b"supercell");
    assert_eq!(sys_uuid, expected_sys);

    let expected_sub = Uuid::new_v5(&expected_ns, b"supercell.subsystem.graupel");
    assert_eq!(sub_uuid, expected_sub);

    let expected_mission = Uuid::new_v5(&expected_ns, b"env_mission");
    assert_eq!(mission_uuid, Some(expected_mission));
}

#[test]
fn test_resolve_uuids_uses_config_fallbacks() {
    let config = IdentityConfig {
        namespace_uuid: Some("11111111-1111-1111-1111-111111111111".to_string()),
        mission_name: Some("config_mission".to_string()),
        ..Default::default()
    };

    let (ns_uuid, _, _, mission_uuid) = config
        .resolve_uuids(None, None)
        .expect("should resolve successfully");

    let expected_ns = Uuid::parse_str("11111111-1111-1111-1111-111111111111").unwrap();
    assert_eq!(ns_uuid, expected_ns);

    let expected_mission = Uuid::new_v5(&expected_ns, b"config_mission");
    assert_eq!(mission_uuid, Some(expected_mission));
}

#[test]
fn test_resolve_uuids_uses_hardcoded_fallback() {
    let config = IdentityConfig::default();

    let (ns_uuid, _, _, mission_uuid) = config
        .resolve_uuids(None, None)
        .expect("should resolve successfully");

    let expected_ns = Uuid::parse_str("507e1ce1-1111-4444-8888-507e1ce11111").unwrap();
    assert_eq!(ns_uuid, expected_ns);
    assert_eq!(mission_uuid, None);
}

#[test]
fn test_resolve_uuids_respects_explicit_legacy_overrides() {
    let config = IdentityConfig {
        system_uuid: Some("33333333-3333-3333-3333-333333333333".to_string()),
        subsystem_uuid: Some("44444444-4444-4444-4444-444444444444".to_string()),
        ..Default::default()
    };

    let (_, sys_uuid, sub_uuid, _) = config
        .resolve_uuids(None, None)
        .expect("should resolve successfully");

    let expected_sys = Uuid::parse_str("33333333-3333-3333-3333-333333333333").unwrap();
    assert_eq!(sys_uuid, expected_sys);

    let expected_sub = Uuid::parse_str("44444444-4444-4444-4444-444444444444").unwrap();
    assert_eq!(sub_uuid, expected_sub);
}
