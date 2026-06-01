//! Integration tests for UDP receive-path behavior in `DisReceiver`.

use std::net::UdpSocket;
use std::time::Duration;

use bytes::BytesMut;
use dis_rs::entity_state::builder::EntityStateBuilder;
use dis_rs::enumerations::PduType;
use dis_rs::model::{EntityId, Location, Pdu, PduBody, PduHeader};

use graupel::config::DisConfig;
use graupel::dis_receiver::DisReceiver;

fn make_entity_state_pdu(exercise_id: u8, entity_id: u16) -> Pdu {
    let body = EntityStateBuilder::new()
        .with_entity_id(EntityId::new(1, 2, entity_id))
        .with_location(Location::new(1000.0 + f64::from(entity_id), 2000.0, 3000.0))
        .build();

    Pdu {
        header: PduHeader::new_v7(exercise_id, PduType::EntityState),
        body: PduBody::EntityState(body),
    }
}

fn serialize_pdus_to_datagram(pdus: &[Pdu]) -> BytesMut {
    let capacity: usize = pdus.iter().map(|pdu| usize::from(pdu.pdu_length())).sum();
    let mut datagram = BytesMut::with_capacity(capacity);
    for pdu in pdus {
        pdu.serialize(&mut datagram)
            .expect("PDU serialization should succeed");
    }
    datagram
}

fn ephemeral_udp_port() -> u16 {
    let socket = UdpSocket::bind("127.0.0.1:0").expect("ephemeral port bind should succeed");
    socket
        .local_addr()
        .expect("local addr should be available")
        .port()
}

#[test]
fn recv_pdu_handles_bundled_datagram_larger_than_1500_bytes() {
    let port = ephemeral_udp_port();
    let config = DisConfig {
        multicast_addr: "127.0.0.1".to_string(),
        port,
        exercise_id: 1,
        multicast_iface: None,
    };

    let mut receiver = DisReceiver::new(&config).expect("receiver should bind on loopback");
    receiver
        .set_read_timeout(Duration::from_secs(1))
        .expect("read timeout should set successfully");

    let sender = UdpSocket::bind("127.0.0.1:0").expect("sender bind should succeed");

    let pdus: Vec<Pdu> = (1_u16..=20)
        .map(|entity_id| make_entity_state_pdu(1, entity_id))
        .collect();
    let datagram = serialize_pdus_to_datagram(&pdus);
    assert!(
        datagram.len() > 1500,
        "test datagram should exceed the minimum Ethernet MTU"
    );

    sender
        .send_to(&datagram, ("127.0.0.1", port))
        .expect("datagram send should succeed");

    let received_pdus = receiver
        .recv_pdu()
        .expect("receive should not error")
        .expect("datagram should be received");

    assert_eq!(
        received_pdus.len(),
        pdus.len(),
        "all bundled PDUs should be returned from one datagram"
    );

    let first_entity = match &received_pdus[0].body {
        PduBody::EntityState(es) => es.entity_id.entity_id,
        other => panic!("expected EntityState PDU, got {other:?}"),
    };
    let last_entity = match &received_pdus[received_pdus.len() - 1].body {
        PduBody::EntityState(es) => es.entity_id.entity_id,
        other => panic!("expected EntityState PDU, got {other:?}"),
    };

    assert_eq!(first_entity, 1, "first bundled PDU should be preserved");
    assert_eq!(last_entity, 20, "last bundled PDU should be preserved");
}

#[test]
fn recv_pdu_returns_none_on_timeout() {
    let port = ephemeral_udp_port();
    let config = DisConfig {
        multicast_addr: "127.0.0.1".to_string(),
        port,
        exercise_id: 1,
        multicast_iface: None,
    };

    let mut receiver = DisReceiver::new(&config).expect("receiver should bind");
    // Extremely short timeout for quick test execution
    receiver
        .set_read_timeout(Duration::from_millis(1))
        .expect("read timeout should set successfully");

    // Don't send anything; just recv
    let result = receiver
        .recv_pdu()
        .expect("should not return an overarching Err on timeout");
    assert!(
        result.is_none(),
        "expected None (timeout/would-block), got Some"
    );
}

#[test]
fn recv_pdu_returns_error_on_malformed_datagram() {
    let port = ephemeral_udp_port();
    let config = DisConfig {
        multicast_addr: "127.0.0.1".to_string(),
        port,
        exercise_id: 1,
        multicast_iface: None,
    };

    let mut receiver = DisReceiver::new(&config).expect("receiver should bind");
    receiver
        .set_read_timeout(Duration::from_secs(1))
        .expect("read timeout should set successfully");

    let sender = UdpSocket::bind("127.0.0.1:0").expect("sender bind should succeed");

    // Send absolute garbage
    let malformed_data = [0xDE, 0xAD, 0xBE, 0xEF, 0x00, 0x01];
    sender
        .send_to(&malformed_data, ("127.0.0.1", port))
        .expect("datagram send should succeed");

    let result = receiver.recv_pdu();
    assert!(
        result.is_err(),
        "expected Err from dis_rs::parse on malformed datagram"
    );
}
