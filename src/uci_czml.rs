//! CZML packet constructors for UCI messages.

use serde::Serialize;
use serde_json::{Map, Value, json};
use sleet_types::uci::v2_5::{
    EsmActivityMt, NavigationReportMt, ObjectStateEnum, ObservationMeasurementReportMt,
    OperatorNotificationMt, PoActivityMt, Point4DType, PointChoice4DType, PositionReportDetailedMt,
    PositionReportMt, PositionSourceIdChoiceType, ServiceStatusMt, SignalReportMt,
    SubsystemStatusMt, SystemStatusMt,
};

/// Result type returned by UCI-to-CZML translation functions.
pub type TranslationResult = serde_json::Result<Value>;

/// Format the stable CZML entity ID string from a UCI UUID.
pub fn format_uci_entity_id(uuid: &str) -> String {
    format!("uci-{uuid}")
}

/// Format the reconnect snapshot key for a stateful UCI message.
///
/// Includes both the UCI `message_type` and primary `uuid` so multiple
/// stateful message facets sharing the same system or subsystem UUID
/// (such as `PositionReport`, `SystemStatus`, and `NavigationReport`, or
/// `SubsystemStatus`, `ESM_Activity`, and `PO_Activity`) coexist in the
/// reconnect snapshot without overwriting one another.
pub fn format_uci_snapshot_key(message_type: &str, uuid: &str) -> String {
    format!("uci-{message_type}-{uuid}")
}

/// Normalize a UCI message type identifier to its canonical wire root name.
pub fn canonical_uci_message_type(message_type: &str) -> &str {
    match message_type {
        "EsmActivity" => "ESM_Activity",
        "PoActivity" => "PO_Activity",
        other => other,
    }
}

/// Return whether a translated UCI message type represents stateful current
/// state that should be retained in the reconnect snapshot.
///
/// Only explicitly allowlisted stateful UCI message types are retained in the
/// reconnect snapshot. High-rate transient detection and alert messages
/// (`SignalReport`, `ObservationMeasurementReport`, `OperatorNotification`) and
/// any unknown or unmapped message types are broadcast live only so memory
/// remains bounded and late-joining clients are not flooded with historical
/// detections or stale alert popups.
pub fn is_snapshot_retained_uci_message(message_type: &str) -> bool {
    matches!(
        canonical_uci_message_type(message_type),
        "PositionReport"
            | "PositionReportDetailed"
            | "NavigationReport"
            | "SystemStatus"
            | "SubsystemStatus"
            | "ServiceStatus"
            | "ESM_Activity"
            | "PO_Activity"
            | "Entity"
    )
}

/// Describe how a translated UCI CZML packet should update the reconnect snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UciSnapshotUpdate {
    /// Transient event/detection message: broadcast live only, do not store in snapshot.
    LiveOnly,
    /// Upsert the serialized CZML packet under the namespaced snapshot key.
    Upsert {
        /// Namespaced reconnect snapshot key (`uci-<message_type>-<uuid>`).
        key: String,
    },
    /// Remove the namespaced snapshot key from the reconnect snapshot.
    Remove {
        /// Namespaced reconnect snapshot key (`uci-<message_type>-<uuid>`).
        key: String,
    },
}

/// Determine the reconnect snapshot update action for a translated UCI CZML packet.
pub fn classify_uci_snapshot_packet(
    message_type: &str,
    packet: &Value,
) -> Option<UciSnapshotUpdate> {
    let entity_packet = packet.as_array()?.get(1)?;
    let effective_type = canonical_uci_message_type(
        entity_packet
            .get("properties")
            .and_then(|props| props.get("message_type"))
            .and_then(Value::as_str)
            .unwrap_or(message_type),
    );

    if !is_snapshot_retained_uci_message(effective_type) {
        return Some(UciSnapshotUpdate::LiveOnly);
    }

    let primary_uuid = entity_packet
        .get("properties")
        .and_then(|props| props.get("primary_uuid"))
        .and_then(Value::as_str)
        .or_else(|| {
            entity_packet
                .get("id")
                .and_then(Value::as_str)
                .and_then(|id| id.strip_prefix("uci-"))
        })?;

    let key = format_uci_snapshot_key(effective_type, primary_uuid);
    if entity_packet.get("delete").and_then(Value::as_bool) == Some(true) {
        Some(UciSnapshotUpdate::Remove { key })
    } else {
        Some(UciSnapshotUpdate::Upsert { key })
    }
}

/// Extract the Mission ID UUID string from a raw UCI JSON message payload.
fn document_packet() -> Value {
    json!({
        "id": "document",
        "name": "graupel",
        "version": "1.0"
    })
}

fn named_uci_payload<T: Serialize>(message_type: &str, message: &T) -> serde_json::Result<Value> {
    let mut payload = Map::new();
    payload.insert(message_type.to_owned(), serde_json::to_value(message)?);
    Ok(Value::Object(payload))
}

fn cartographic_degrees(point: &Point4DType) -> Value {
    json!([
        point.longitude.to_degrees(),
        point.latitude.to_degrees(),
        point.altitude
    ])
}

fn entity_packet<T: Serialize>(
    message_type: &str,
    uuid: &str,
    message: &T,
    point: Option<&Point4DType>,
) -> TranslationResult {
    let mut entity_packet = Map::new();
    entity_packet.insert("id".to_owned(), Value::String(format_uci_entity_id(uuid)));

    if let Some(point) = point {
        entity_packet.insert(
            "position".to_owned(),
            json!({ "cartographicDegrees": cartographic_degrees(point) }),
        );
    }

    entity_packet.insert(
        "properties".to_owned(),
        json!({
            "source": "uci",
            "message_type": message_type,
            "primary_uuid": uuid,
            "uci": named_uci_payload(message_type, message)?
        }),
    );

    Ok(json!([document_packet(), Value::Object(entity_packet)]))
}

fn delete_packet(uuid: &str) -> Value {
    json!([
        document_packet(),
        json!({"id": format_uci_entity_id(uuid), "delete": true})
    ])
}

fn packet_with_object_state<T: Serialize>(
    message_type: &str,
    uuid: &str,
    message: &T,
    object_state: Option<&ObjectStateEnum>,
    point: Option<&Point4DType>,
) -> TranslationResult {
    if object_state == Some(&ObjectStateEnum::Removed) {
        Ok(delete_packet(uuid))
    } else {
        entity_packet(message_type, uuid, message, point)
    }
}

fn position_source_uuid(source: &PositionSourceIdChoiceType) -> &str {
    match source {
        PositionSourceIdChoiceType::SystemId { system_id } => &system_id.uuid,
        PositionSourceIdChoiceType::SubsystemId { subsystem_id } => &subsystem_id.uuid,
        PositionSourceIdChoiceType::ServiceId { service_id } => &service_id.uuid,
    }
}

fn first_detailed_absolute_point(message: &PositionReportDetailedMt) -> Option<&Point4DType> {
    message
        .message_data
        .position_report_data
        .iter()
        .find_map(|data| match &data.kinematics.position {
            PointChoice4DType::AbsolutePoint { absolute_point } => Some(absolute_point),
            PointChoice4DType::RelativePoint { .. } => None,
        })
}

/// Translate a UCI `PositionReport` message into a CZML packet.
pub fn translate_position_report(message: &PositionReportMt) -> TranslationResult {
    entity_packet(
        "PositionReport",
        &message.message_data.system_id.uuid,
        message,
        Some(&message.message_data.inertial_state.position),
    )
}

/// Translate a UCI `PositionReportDetailed` message into a CZML packet.
pub fn translate_position_report_detailed(message: &PositionReportDetailedMt) -> TranslationResult {
    let uuid = message
        .message_data
        .position_report_data
        .first()
        .map_or_else(
            || message.message_header.system_id.uuid.as_str(),
            |data| position_source_uuid(&data.position_source),
        );

    entity_packet(
        "PositionReportDetailed",
        uuid,
        message,
        first_detailed_absolute_point(message),
    )
}

/// Translate a UCI `NavigationReport` message into a CZML packet.
pub fn translate_navigation_report(message: &NavigationReportMt) -> TranslationResult {
    entity_packet(
        "NavigationReport",
        &message.message_data.system_id.uuid,
        message,
        None,
    )
}

/// Translate a UCI `SystemStatus` message into a CZML packet.
pub fn translate_system_status(message: &SystemStatusMt) -> TranslationResult {
    entity_packet(
        "SystemStatus",
        &message.message_data.system_id.uuid,
        message,
        None,
    )
}

/// Translate a UCI `SubsystemStatus` message into a CZML packet.
pub fn translate_subsystem_status(message: &SubsystemStatusMt) -> TranslationResult {
    entity_packet(
        "SubsystemStatus",
        &message.message_data.subsystem_id.uuid,
        message,
        None,
    )
}

/// Translate a UCI `ServiceStatus` message into a CZML packet.
pub fn translate_service_status(message: &ServiceStatusMt) -> TranslationResult {
    entity_packet(
        "ServiceStatus",
        &message.message_data.service_id.uuid,
        message,
        None,
    )
}

/// Translate a UCI `OperatorNotification` message into a CZML packet.
pub fn translate_operator_notification(message: &OperatorNotificationMt) -> TranslationResult {
    packet_with_object_state(
        "OperatorNotification",
        &message.message_data.operator_notification_id.uuid,
        message,
        message.object_state.as_ref(),
        None,
    )
}

/// Translate a UCI `ESM_Activity` message into a CZML packet.
pub fn translate_esm_activity(message: &EsmActivityMt) -> TranslationResult {
    packet_with_object_state(
        "ESM_Activity",
        &message.message_data.subsystem_id.uuid,
        message,
        message.object_state.as_ref(),
        None,
    )
}

/// Translate a UCI `SignalReport` message into a CZML packet.
pub fn translate_signal_report(message: &SignalReportMt) -> TranslationResult {
    packet_with_object_state(
        "SignalReport",
        &message.message_data.signal_report_id.uuid,
        message,
        message.object_state.as_ref(),
        None,
    )
}

/// Translate a UCI `PO_Activity` message into a CZML packet.
pub fn translate_po_activity(message: &PoActivityMt) -> TranslationResult {
    packet_with_object_state(
        "PO_Activity",
        &message.message_data.subsystem_id.uuid,
        message,
        message.object_state.as_ref(),
        None,
    )
}

/// Translate a UCI `ObservationMeasurementReport` message into a CZML packet.
pub fn translate_observation_measurement_report(
    message: &ObservationMeasurementReportMt,
) -> TranslationResult {
    packet_with_object_state(
        "ObservationMeasurementReport",
        &message.message_data.observation_measurement_report_id.uuid,
        message,
        message.object_state.as_ref(),
        None,
    )
}
