//! CZML packet construction tests — raw ECEF pass-through.

use std::time::Instant;

use dis_rs::entity_state::builder::EntityStateBuilder;
use dis_rs::enumerations::ForceId;
use dis_rs::model::{EntityId, Location, VectorF32};

use graupel::czml::{entity_add_packet, entity_delete_packet, format_entity_id};
use graupel::registry::TrackedEntity;

fn make_tracked(
    site_id: u16,
    application_id: u16,
    entity_id: u16,
    force_id: ForceId,
    x: f64,
    y: f64,
    z: f64,
) -> TrackedEntity {
    let pdu = EntityStateBuilder::new()
        .with_entity_id(EntityId::new(site_id, application_id, entity_id))
        .with_force_id(force_id)
        .with_location(Location::new(x, y, z))
        .with_velocity(VectorF32::new(10.0, 20.0, 30.0))
        .build();
    TrackedEntity {
        pdu,
        last_timestamp: 1,
        last_seen: Instant::now(),
    }
}

#[test]
fn format_entity_id_works() {
    assert_eq!(format_entity_id(1, 2, 3), "dis-1-2-3");
    assert_eq!(format_entity_id(0, 0, 0), "dis-0-0-0");
}

#[test]
fn add_packet_has_cartesian_position() {
    let entity = make_tracked(1, 1, 7, ForceId::Friendly, 100.0, 200.0, 300.0);
    let packet = entity_add_packet(&entity);

    let entity_pkt = &packet[1];
    assert_eq!(entity_pkt["id"], "dis-1-1-7");

    let cart = &entity_pkt["position"]["cartesian"];
    assert_eq!(cart[0], 100.0);
    assert_eq!(cart[1], 200.0);
    assert_eq!(cart[2], 300.0);
}

#[test]
fn add_packet_has_ecef_velocity() {
    let entity = make_tracked(1, 1, 7, ForceId::Friendly, 0.0, 0.0, 0.0);
    let packet = entity_add_packet(&entity);

    let props = &packet[1]["properties"];
    assert_eq!(props["vx"], 10.0);
    assert_eq!(props["vy"], 20.0);
    assert_eq!(props["vz"], 30.0);
}

#[test]
fn add_packet_has_force_id() {
    let entity = make_tracked(1, 1, 7, ForceId::Opposing, 0.0, 0.0, 0.0);
    let packet = entity_add_packet(&entity);
    assert_eq!(packet[1]["properties"]["force_id"], 2);
}

#[test]
fn add_packet_has_dis_timestamp() {
    let mut entity = make_tracked(1, 1, 7, ForceId::Friendly, 0.0, 0.0, 0.0);
    entity.last_timestamp = 12345;
    let packet = entity_add_packet(&entity);
    let props = &packet[1]["properties"];
    assert_eq!(props["dis_timestamp"], 12345);
}

#[test]
fn add_packet_has_drm_integer() {
    let entity = make_tracked(1, 1, 7, ForceId::Friendly, 0.0, 0.0, 0.0);
    let packet = entity_add_packet(&entity);
    // Default DR algorithm is Other (0)
    let drm = packet[1]["properties"]["drm"].as_u64().unwrap();
    assert!(drm <= 9, "DR algorithm should be a small integer");
}

#[test]
fn delete_packet_structure() {
    let packet = entity_delete_packet("dis-1-1-7");
    assert_eq!(packet[0]["id"], "document");
    assert_eq!(packet[1]["id"], "dis-1-1-7");
    assert_eq!(packet[1]["delete"], true);
}

#[test]
fn update_packet_is_structurally_identical_to_add_packet() {
    let entity = make_tracked(1, 1, 7, ForceId::Friendly, 100.0, 200.0, 300.0);

    let add_packet = entity_add_packet(&entity);
    let update_packet = graupel::czml::entity_update_packet(&entity);

    assert_eq!(
        add_packet, update_packet,
        "Update packet must be identical to add packet so CesiumJS merges updates by ID smoothly"
    );
}

#[test]
fn no_cartographic_degrees() {
    let entity = make_tracked(1, 1, 7, ForceId::Friendly, 100.0, 200.0, 300.0);
    let packet = entity_add_packet(&entity);
    // Must NOT have cartographicDegrees — we use cartesian only
    assert!(packet[1]["position"]["cartographicDegrees"].is_null());
}
