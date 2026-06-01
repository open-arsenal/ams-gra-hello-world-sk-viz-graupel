//! Integration tests for `dis-rs` `EntityState` serialize/parse round-trips.
//!
//! These tests validate Graupel's DIS ingestion assumptions:
//! - a single serialized PDU parses back correctly,
//! - a datagram containing multiple serialized PDUs parses to all PDUs in order.

use bytes::BytesMut;
use dis_rs::BodyRaw;
use dis_rs::entity_state::model::EntityState;
use dis_rs::enumerations::PduType;
use dis_rs::model::{EntityId, Location, Pdu, PduBody, PduHeader};

/// Build a minimal `EntityState` PDU for round-trip tests.
fn make_entity_state_pdu(exercise_id: u8, entity_id: u16, x: f64, y: f64, z: f64) -> Pdu {
    let body = EntityState::builder()
        .with_entity_id(EntityId::new(1, 2, entity_id))
        .with_location(Location::new(x, y, z))
        .build();

    Pdu {
        header: PduHeader::new_v7(exercise_id, PduType::EntityState),
        body: PduBody::EntityState(body),
    }
}

/// Serialize one PDU into a caller-provided buffer.
fn serialize_pdu(buf: &mut BytesMut, pdu: &Pdu) {
    pdu.serialize(buf).expect("PDU serialization failed");
}

#[test]
fn entity_state_round_trip_parses_single_pdu() {
    let site_id: u16 = 1;
    let application_id: u16 = 2;
    let entity_id: u16 = 7;

    let x = 1_000.0_f64;
    let y = 2_000.0_f64;
    let z = 3_000.0_f64;

    let pdu = make_entity_state_pdu(42, entity_id, x, y, z);

    let mut buf = BytesMut::with_capacity(pdu.pdu_length() as usize);
    serialize_pdu(&mut buf, &pdu);

    let pdus = dis_rs::parse(&buf).expect("PDU parse failed");
    assert_eq!(pdus.len(), 1, "expected exactly one parsed PDU");

    let parsed = &pdus[0];
    assert_eq!(parsed.header.pdu_type, PduType::EntityState);

    let es = match &parsed.body {
        PduBody::EntityState(b) => b,
        other => panic!("expected EntityState body, got {other:?}"),
    };

    assert_eq!(es.entity_id.simulation_address.site_id, site_id);
    assert_eq!(
        es.entity_id.simulation_address.application_id,
        application_id
    );
    assert_eq!(es.entity_id.entity_id, entity_id);

    let tol = 1e-6;
    assert!((es.entity_location.x_coordinate - x).abs() < tol);
    assert!((es.entity_location.y_coordinate - y).abs() < tol);
    assert!((es.entity_location.z_coordinate - z).abs() < tol);
}

#[test]
fn parse_returns_all_pdus_from_bundled_datagram() {
    let first = make_entity_state_pdu(7, 100, 1_000.0, 2_000.0, 3_000.0);
    let second = make_entity_state_pdu(7, 200, 4_000.0, 5_000.0, 6_000.0);

    let mut buf = BytesMut::with_capacity((first.pdu_length() + second.pdu_length()) as usize);
    serialize_pdu(&mut buf, &first);
    serialize_pdu(&mut buf, &second);

    let pdus = dis_rs::parse(&buf).expect("bundled PDU parse failed");
    assert_eq!(pdus.len(), 2, "expected both PDUs to be parsed");

    let first_entity = match &pdus[0].body {
        PduBody::EntityState(es) => es.entity_id.entity_id,
        other => panic!("expected EntityState for first PDU, got {other:?}"),
    };
    let second_entity = match &pdus[1].body {
        PduBody::EntityState(es) => es.entity_id.entity_id,
        other => panic!("expected EntityState for second PDU, got {other:?}"),
    };

    assert_eq!(first_entity, 100, "first PDU entity_id mismatch");
    assert_eq!(second_entity, 200, "second PDU entity_id mismatch");
}
