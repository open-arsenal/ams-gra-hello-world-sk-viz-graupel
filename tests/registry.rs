//! Registry unit tests — simplified for transparent pass-through model.

use std::time::{Duration, Instant};

use dis_rs::entity_state::builder::EntityStateBuilder;
use dis_rs::model::{EntityId, Location};

use graupel::registry::{EntityKey, EntityRegistry, RegistryEvent};

fn make_es(site: u16, app: u16, entity: u16) -> dis_rs::entity_state::model::EntityState {
    EntityStateBuilder::new()
        .with_entity_id(EntityId::new(site, app, entity))
        .with_location(Location::new(0.0, 0.0, 0.0))
        .build()
}

#[test]
fn first_insert_returns_added() {
    let mut reg = EntityRegistry::new();
    let es = make_es(1, 2, 3);
    let t0 = Instant::now();
    let event = reg.update(&es, 1, t0);
    assert_eq!(event, Some(RegistryEvent::Added(EntityKey::new(1, 2, 3))));
    assert_eq!(reg.len(), 1);
}

#[test]
fn second_insert_returns_updated() {
    let mut reg = EntityRegistry::new();
    let es = make_es(1, 2, 3);
    let t0 = Instant::now();
    let t1 = t0 + Duration::from_millis(100);
    let ev0 = reg.update(&es, 1, t0);
    let ev1 = reg.update(&es, 2, t1);
    assert_eq!(ev0, Some(RegistryEvent::Added(EntityKey::new(1, 2, 3))));
    assert_eq!(ev1, Some(RegistryEvent::Updated(EntityKey::new(1, 2, 3))));
    assert_eq!(reg.len(), 1);
}

#[test]
fn expire_reapable_removes_old() {
    let mut reg = EntityRegistry::new();
    let es = make_es(1, 1, 1);
    let t0 = Instant::now();
    reg.update(&es, 1, t0);
    let expired = reg.expire_reapable(t0 + Duration::from_secs(10), Duration::from_secs(5));
    assert_eq!(expired.len(), 1);
    assert!(reg.is_empty());
}

#[test]
fn expire_keeps_fresh() {
    let mut reg = EntityRegistry::new();
    let es = make_es(1, 1, 1);
    let t0 = Instant::now();
    reg.update(&es, 1, t0);
    let expired = reg.expire_reapable(t0 + Duration::from_secs(3), Duration::from_secs(5));
    assert!(expired.is_empty());
    assert_eq!(reg.len(), 1);
}

#[test]
fn expire_reapable_expires_at_exact_timeout_boundary() {
    let mut reg = EntityRegistry::new();
    let es = make_es(1, 1, 1);
    let t0 = Instant::now();
    reg.update(&es, 1, t0);

    let expired = reg.expire_reapable(t0 + Duration::from_secs(5), Duration::from_secs(5));

    assert_eq!(expired.len(), 1);
    assert!(reg.is_empty());
}

#[test]
fn expire_reapable_keeps_entity_just_before_timeout_boundary() {
    let mut reg = EntityRegistry::new();
    let es = make_es(1, 1, 1);
    let t0 = Instant::now();
    reg.update(&es, 1, t0);

    let just_before_timeout = (t0 + Duration::from_secs(5))
        .checked_sub(Duration::from_nanos(1))
        .expect("subtracting one nanosecond from timeout boundary should stay in range");
    let expired = reg.expire_reapable(just_before_timeout, Duration::from_secs(5));

    assert!(expired.is_empty());
    assert_eq!(reg.len(), 1);
}

#[test]
fn expire_reapable_expires_entity_just_after_timeout_boundary() {
    let mut reg = EntityRegistry::new();
    let es = make_es(1, 1, 1);
    let t0 = Instant::now();
    reg.update(&es, 1, t0);

    let just_after_timeout = t0 + Duration::from_secs(5) + Duration::from_nanos(1);
    let expired = reg.expire_reapable(just_after_timeout, Duration::from_secs(5));

    assert_eq!(expired.len(), 1);
    assert!(reg.is_empty());
}

#[test]
fn reappearance_after_expiry() {
    let mut reg = EntityRegistry::new();
    let es = make_es(1, 1, 1);
    let t0 = Instant::now();
    reg.update(&es, 1, t0);
    reg.expire_reapable(t0 + Duration::from_secs(10), Duration::from_secs(5));
    assert!(reg.is_empty());
    let t_reappear = t0 + Duration::from_secs(20);
    let ev = reg.update(&es, 2, t_reappear);
    assert_eq!(ev, Some(RegistryEvent::Added(EntityKey::new(1, 1, 1))));
}

#[test]
fn multiple_entities_independent() {
    let mut reg = EntityRegistry::new();
    let es_a = make_es(1, 1, 1);
    let es_b = make_es(1, 1, 2);
    let t0 = Instant::now();
    let t1 = t0 + Duration::from_secs(6);
    reg.update(&es_a, 1, t0);
    reg.update(&es_b, 1, t0);
    reg.update(&es_a, 2, t1);
    let expired = reg.expire_reapable(t1 + Duration::from_secs(1), Duration::from_secs(5));
    assert_eq!(expired.len(), 1);
    assert_eq!(expired[0].entity_id(), 2);
    assert_eq!(reg.len(), 1);
}
