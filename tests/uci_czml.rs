//! UCI CZML packet construction tests.

use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use sleet_types::uci::v2_5::{
    EsmActivityMt, NavigationReportMt, ObservationMeasurementReportMt, OperatorNotificationMt,
    PoActivityMt, PositionReportDetailedMt, PositionReportMt, ServiceStatusMt, SignalReportMt,
    SubsystemStatusMt, SystemStatusMt,
};

use graupel::uci_czml::{
    format_uci_entity_id, translate_esm_activity, translate_navigation_report,
    translate_observation_measurement_report, translate_operator_notification,
    translate_po_activity, translate_position_report, translate_position_report_detailed,
    translate_service_status, translate_signal_report, translate_subsystem_status,
    translate_system_status,
};

const UUID: &str = "550e8400-e29b-41d4-a716-446655440000";
const EXPECTED_ID: &str = "uci-550e8400-e29b-41d4-a716-446655440000";

fn fixture_value(text: &str) -> Value {
    serde_json::from_str(text).expect("fixture should be valid JSON")
}

fn fixture_message<T: DeserializeOwned>(text: &str, message_type: &str) -> T {
    let value = fixture_value(text);
    serde_json::from_value(value[message_type].clone()).expect("fixture should match UCI type")
}

fn assert_close(actual: f64, expected: f64) {
    let delta = (actual - expected).abs();
    assert!(
        delta < 1.0e-12,
        "expected {actual} to be within 1e-12 of {expected}; delta={delta}"
    );
}

#[test]
fn format_uci_entity_id_prefixes_uuid() {
    assert_eq!(format_uci_entity_id(UUID), EXPECTED_ID);
}

#[test]
fn translates_all_supported_messages_with_uci_namespace_and_raw_payload() {
    let position_report: PositionReportMt = fixture_message(
        include_str!("../sleet/tests/fixtures/uci/v2_5/PositionReport.json"),
        "PositionReport",
    );
    let position_report_detailed: PositionReportDetailedMt = fixture_message(
        include_str!("../sleet/tests/fixtures/uci/v2_5/PositionReportDetailed.json"),
        "PositionReportDetailed",
    );
    let navigation_report: NavigationReportMt = fixture_message(
        include_str!("../sleet/tests/fixtures/uci/v2_5/NavigationReport.json"),
        "NavigationReport",
    );
    let system_status: SystemStatusMt = fixture_message(
        include_str!("../sleet/tests/fixtures/uci/v2_5/SystemStatus.json"),
        "SystemStatus",
    );
    let subsystem_status: SubsystemStatusMt = fixture_message(
        include_str!("../sleet/tests/fixtures/uci/v2_5/SubsystemStatus.json"),
        "SubsystemStatus",
    );
    let service_status: ServiceStatusMt = fixture_message(
        include_str!("../sleet/tests/fixtures/uci/v2_5/ServiceStatus.json"),
        "ServiceStatus",
    );
    let operator_notification: OperatorNotificationMt = fixture_message(
        include_str!("../sleet/tests/fixtures/uci/v2_5/OperatorNotification.json"),
        "OperatorNotification",
    );
    let esm_activity: EsmActivityMt = fixture_message(
        include_str!("../sleet/tests/fixtures/uci/v2_5/ESM_Activity.json"),
        "ESM_Activity",
    );
    let signal_report: SignalReportMt = fixture_message(
        include_str!("../sleet/tests/fixtures/uci/v2_5/SignalReport.json"),
        "SignalReport",
    );
    let po_activity: PoActivityMt = fixture_message(
        include_str!("../sleet/tests/fixtures/uci/v2_5/PO_Activity.json"),
        "PO_Activity",
    );
    let observation_measurement_report: ObservationMeasurementReportMt = fixture_message(
        include_str!("../sleet/tests/fixtures/uci/v2_5/ObservationMeasurementReport.json"),
        "ObservationMeasurementReport",
    );

    let packets = [
        (
            "PositionReport",
            translate_position_report(&position_report).expect("translation should succeed"),
        ),
        (
            "PositionReportDetailed",
            translate_position_report_detailed(&position_report_detailed)
                .expect("translation should succeed"),
        ),
        (
            "NavigationReport",
            translate_navigation_report(&navigation_report).expect("translation should succeed"),
        ),
        (
            "SystemStatus",
            translate_system_status(&system_status).expect("translation should succeed"),
        ),
        (
            "SubsystemStatus",
            translate_subsystem_status(&subsystem_status).expect("translation should succeed"),
        ),
        (
            "ServiceStatus",
            translate_service_status(&service_status).expect("translation should succeed"),
        ),
        (
            "OperatorNotification",
            translate_operator_notification(&operator_notification)
                .expect("translation should succeed"),
        ),
        (
            "ESM_Activity",
            translate_esm_activity(&esm_activity).expect("translation should succeed"),
        ),
        (
            "SignalReport",
            translate_signal_report(&signal_report).expect("translation should succeed"),
        ),
        (
            "PO_Activity",
            translate_po_activity(&po_activity).expect("translation should succeed"),
        ),
        (
            "ObservationMeasurementReport",
            translate_observation_measurement_report(&observation_measurement_report)
                .expect("translation should succeed"),
        ),
    ];

    for (message_type, packet) in packets {
        assert_eq!(packet[0]["id"], "document");
        assert_eq!(packet[1]["id"], EXPECTED_ID);

        let properties = &packet[1]["properties"];
        assert_eq!(properties["source"], "uci");
        assert_eq!(properties["message_type"], message_type);
        assert_eq!(properties["primary_uuid"], UUID);
        assert!(
            properties["uci"][message_type].is_object(),
            "raw payload for {message_type} should be preserved under properties.uci"
        );
    }
}

#[test]
fn position_report_uses_cesium_cartographic_degrees() {
    let message: PositionReportMt = fixture_message(
        include_str!("../sleet/tests/fixtures/uci/v2_5/PositionReport.json"),
        "PositionReport",
    );

    let packet = translate_position_report(&message).expect("translation should succeed");
    let cartographic_degrees = &packet[1]["position"]["cartographicDegrees"];

    assert_close(
        cartographic_degrees[0]
            .as_f64()
            .expect("longitude should be numeric"),
        1.0_f64.to_degrees(),
    );
    assert_close(
        cartographic_degrees[1]
            .as_f64()
            .expect("latitude should be numeric"),
        1.0_f64.to_degrees(),
    );
    assert_eq!(cartographic_degrees[2], 1.0);
    assert!(packet[1]["position"]["cartesian"].is_null());
}

#[test]
fn relative_position_report_detailed_does_not_invent_position() {
    let message: PositionReportDetailedMt = fixture_message(
        include_str!("../sleet/tests/fixtures/uci/v2_5/PositionReportDetailed.json"),
        "PositionReportDetailed",
    );

    let packet = translate_position_report_detailed(&message).expect("translation should succeed");

    assert!(packet[1]["position"].is_null());
    assert_eq!(
        packet[1]["properties"]["uci"]["PositionReportDetailed"]["MessageData"]["PositionReportData"]
            [0]["Kinematics"]["Position"]["RelativePoint"]["ReferenceFrameID"]["UUID"],
        UUID
    );
}

#[test]
fn removed_object_state_emits_delete_packet() {
    let mut value = fixture_value(include_str!(
        "../sleet/tests/fixtures/uci/v2_5/SignalReport.json"
    ));
    value["SignalReport"]["ObjectState"] = json!("REMOVED");
    let message: SignalReportMt = serde_json::from_value(value["SignalReport"].clone())
        .expect("modified fixture should match SignalReport");

    let packet = translate_signal_report(&message).expect("translation should succeed");

    assert_eq!(packet[0]["id"], "document");
    assert_eq!(packet[1]["id"], EXPECTED_ID);
    assert_eq!(packet[1]["delete"], true);
    assert!(packet[1]["properties"].is_null());
}
