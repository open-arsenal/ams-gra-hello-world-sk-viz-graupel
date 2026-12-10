//! Exercise-ID filtering tests.

use std::time::Instant;

use bytes::BytesMut;
use dis_rs::entity_state::builder::EntityStateBuilder;
use dis_rs::enumerations::PduType;
use dis_rs::model::{EntityId, Location, Pdu, PduBody, PduHeader};

use graupel::exercise_filter::{configured_exercise_id_u8, exercise_matches};
use graupel::registry::EntityRegistry;

fn make_entity_state_pdu(exercise_id: u8, entity_id: u16) -> Pdu {
    let body = EntityStateBuilder::new()
        .with_entity_id(EntityId::new(1, 2, entity_id))
        .with_location(Location::new(1000.0, 2000.0, 3000.0))
        .build();

    Pdu {
        header: PduHeader::new_v7(exercise_id, PduType::EntityState),
        body: PduBody::EntityState(body),
    }
}

fn serialize_pdu(buf: &mut BytesMut, pdu: &Pdu) {
    pdu.serialize(buf).expect("PDU serialization failed");
}

#[test]
fn configured_exercise_id_accepts_in_range_value() {
    assert_eq!(configured_exercise_id_u8(1).unwrap(), 1);
}

#[test]
fn configured_exercise_id_accepts_u8_max() {
    assert_eq!(configured_exercise_id_u8(255).unwrap(), 255);
}

#[test]
fn configured_exercise_id_rejects_out_of_range_value() {
    assert!(configured_exercise_id_u8(256).is_err());
}

#[test]
fn exercise_matches_returns_true_for_exact_match() {
    assert!(exercise_matches(1, 1));
}

#[test]
fn exercise_matches_returns_false_for_mismatch() {
    assert!(!exercise_matches(1, 2));
}

#[test]
fn bundled_datagram_with_mixed_exercise_ids_only_admits_matching_entity() {
    let configured = configured_exercise_id_u8(7).unwrap();

    let accepted = make_entity_state_pdu(7, 100);
    let dropped = make_entity_state_pdu(8, 200);

    let mut datagram =
        BytesMut::with_capacity((accepted.pdu_length() + dropped.pdu_length()) as usize);
    serialize_pdu(&mut datagram, &accepted);
    serialize_pdu(&mut datagram, &dropped);

    let parsed = dis_rs::parse(&datagram).expect("bundled datagram should parse");
    assert_eq!(parsed.len(), 2, "expected both bundled PDUs to parse");

    let mut registry = EntityRegistry::new();
    let now = Instant::now();

    for pdu in &parsed {
        if exercise_matches(configured, pdu.header.exercise_id)
            && let PduBody::EntityState(es) = &pdu.body
        {
            let _ = registry.update(es, pdu.header.timestamp.to_u32(), now);
        }
    }

    assert_eq!(
        registry.len(),
        1,
        "only matching exercise should be tracked"
    );
    let only = registry.entities().next().unwrap().0;
    assert_eq!(only.site_id, 1);
    assert_eq!(only.application_id, 2);
    assert_eq!(only.entity_id, 100);
}
