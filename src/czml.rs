//! CZML packet constructors for DIS entity updates.

use dis_rs::enumerations::ForceId;
use serde_json::{Value, json};

use crate::registry::TrackedEntity;

/// Format the stable CZML entity ID string from a DIS identity triplet.
pub fn format_entity_id(site_id: u16, application_id: u16, entity_id: u16) -> String {
    format!("dis-{site_id}-{application_id}-{entity_id}")
}

/// Map a [`ForceId`] to an integer for the properties bag.
const fn force_id_to_int(force_id: ForceId) -> u8 {
    match force_id {
        ForceId::Friendly
        | ForceId::Friendly2
        | ForceId::Friendly3
        | ForceId::Friendly4
        | ForceId::Friendly5
        | ForceId::Friendly6
        | ForceId::Friendly7
        | ForceId::Friendly8
        | ForceId::Friendly9
        | ForceId::Friendly10 => 1,
        ForceId::Opposing
        | ForceId::Opposing2
        | ForceId::Opposing3
        | ForceId::Opposing4
        | ForceId::Opposing5
        | ForceId::Opposing6
        | ForceId::Opposing7
        | ForceId::Opposing8
        | ForceId::Opposing9
        | ForceId::Opposing10 => 2,
        ForceId::Neutral
        | ForceId::Neutral2
        | ForceId::Neutral3
        | ForceId::Neutral4
        | ForceId::Neutral5
        | ForceId::Neutral6
        | ForceId::Neutral7
        | ForceId::Neutral8
        | ForceId::Neutral9
        | ForceId::Neutral10 => 3,
        _ => 0,
    }
}

/// DR algorithm enum to integer (DIS UID 44 value).
fn dr_algorithm_int(alg: dis_rs::enumerations::DeadReckoningAlgorithm) -> u8 {
    u8::from(alg)
}

fn document_packet() -> Value {
    json!({
        "id": "document",
        "name": "graupel",
        "version": "1.0"
    })
}

/// Build an add/update packet from a tracked entity.
pub fn entity_add_packet(entity: &TrackedEntity) -> Value {
    let id = format_entity_id(
        entity.site_id(),
        entity.application_id(),
        entity.entity_id(),
    );
    let et = entity.entity_type();
    let marking = entity.pdu.entity_marking.marking_string.trim().to_string();

    let loc = &entity.pdu.entity_location;
    let vel = &entity.pdu.entity_linear_velocity;
    let orient = &entity.pdu.entity_orientation;
    let dr = &entity.pdu.dead_reckoning_parameters;
    let accel = &dr.linear_acceleration;
    let ang_vel = &dr.angular_velocity;

    let appearance: u32 = (&entity.pdu.entity_appearance).into();

    let entity_packet = json!({
        "id": id,
        "position": {
            "cartesian": [loc.x_coordinate, loc.y_coordinate, loc.z_coordinate]
        },
        "properties": {
            "vx": vel.first_vector_component,
            "vy": vel.second_vector_component,
            "vz": vel.third_vector_component,
            "ax": accel.first_vector_component,
            "ay": accel.second_vector_component,
            "az": accel.third_vector_component,
            "psi": orient.psi,
            "theta": orient.theta,
            "phi": orient.phi,
            "dp": ang_vel.first_vector_component,
            "dq": ang_vel.second_vector_component,
            "dr_rate": ang_vel.third_vector_component,
            "drm": dr_algorithm_int(dr.algorithm),
            "dis_timestamp": entity.last_timestamp,
            "force_id": force_id_to_int(*entity.force_id()),
            "entity_type_kind": u8::from(et.kind),
            "entity_type_domain": u8::from(et.domain),
            "entity_type_country": u16::from(et.country),
            "entity_type_category": et.category,
            "entity_type_subcategory": et.subcategory,
            "entity_type_specific": et.specific,
            "entity_type_extra": et.extra,
            "marking": marking,
            "appearance": appearance
        }
    });

    json!([document_packet(), entity_packet])
}

/// Update packet is structurally identical to add — `CesiumJS` merges by `id`.
pub fn entity_update_packet(entity: &TrackedEntity) -> Value {
    entity_add_packet(entity)
}

/// Delete packet.
pub fn entity_delete_packet(entity_id: &str) -> Value {
    json!([document_packet(), json!({"id": entity_id, "delete": true})])
}
