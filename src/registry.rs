//! Entity registry keyed by DIS identity triplets.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use dis_rs::entity_state::model::EntityState;

/// Identify a DIS entity by site, application, and entity IDs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct EntityKey {
    /// Simulation site identifier.
    pub site_id: u16,
    /// Simulation application identifier.
    pub application_id: u16,
    /// Entity identifier.
    pub entity_id: u16,
}

impl EntityKey {
    /// Build an entity key from the DIS identity triplet.
    pub const fn new(site_id: u16, application_id: u16, entity_id: u16) -> Self {
        Self {
            site_id,
            application_id,
            entity_id,
        }
    }
}

/// Store an entity's latest PDU and last-seen timestamp.
#[derive(Debug, Clone)]
pub struct TrackedEntity {
    /// Keep the most recent raw `EntityState` body for this entity.
    pub pdu: EntityState,
    /// DIS authoritative timestamp from the PDU header.
    pub last_timestamp: u32,
    /// Record the monotonic timestamp of the latest update.
    pub last_seen: Instant,
}

impl TrackedEntity {
    /// Return the entity identifier.
    pub const fn entity_id(&self) -> u16 {
        self.pdu.entity_id.entity_id
    }

    /// Return the simulation site identifier.
    pub const fn site_id(&self) -> u16 {
        self.pdu.entity_id.simulation_address.site_id
    }

    /// Return the simulation application identifier.
    pub const fn application_id(&self) -> u16 {
        self.pdu.entity_id.simulation_address.application_id
    }

    /// Return the entity force identifier.
    pub const fn force_id(&self) -> &dis_rs::enumerations::ForceId {
        &self.pdu.force_id
    }

    /// Return the entity type metadata.
    pub const fn entity_type(&self) -> &dis_rs::model::EntityType {
        &self.pdu.entity_type
    }
}

/// Represent the lifecycle outcome of an [`EntityRegistry::update`] call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegistryEvent {
    /// Mark that an entity key entered the registry for the first time.
    Added(EntityKey),
    /// Mark that an existing entity key received a refresh.
    Updated(EntityKey),
}

/// Maximum number of concurrent DIS entities tracked in [`EntityRegistry`].
pub const MAX_TRACKED_ENTITIES: usize = 1024;

/// Hold all live tracked entities.
#[derive(Debug)]
pub struct EntityRegistry {
    entities: HashMap<EntityKey, TrackedEntity>,
    max_entities: usize,
}

impl Default for EntityRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl EntityRegistry {
    /// Create an empty entity registry with the default capacity bound ([`MAX_TRACKED_ENTITIES`]).
    pub fn new() -> Self {
        Self::with_max_entities(MAX_TRACKED_ENTITIES)
    }

    /// Create an empty entity registry with a custom maximum entity count bound.
    pub fn with_max_entities(max_entities: usize) -> Self {
        Self {
            entities: HashMap::new(),
            max_entities: max_entities.max(1),
        }
    }

    /// Insert or refresh an entity from a parsed `EntityState`.
    pub fn update(
        &mut self,
        es: &EntityState,
        time_stamp: u32,
        now: Instant,
    ) -> Option<RegistryEvent> {
        let key = EntityKey::new(
            es.entity_id.simulation_address.site_id,
            es.entity_id.simulation_address.application_id,
            es.entity_id.entity_id,
        );

        let tracked = TrackedEntity {
            pdu: es.clone(),
            last_timestamp: time_stamp,
            last_seen: now,
        };

        if let Some(existing) = self.entities.get_mut(&key) {
            existing.last_seen = now;

            #[allow(clippy::cast_possible_wrap)]
            let diff = time_stamp.wrapping_sub(existing.last_timestamp) as i32;

            // Allow unsequenced updates (time_stamp == 0) and ignore identical
            // timestamps only if timestamps are being actively used.
            if diff < 0 || (diff == 0 && time_stamp != 0) {
                return None;
            }

            *existing = tracked;
            Some(RegistryEvent::Updated(key))
        } else {
            if self.entities.len() >= self.max_entities {
                return None;
            }
            self.entities.insert(key, tracked);
            Some(RegistryEvent::Added(key))
        }
    }

    /// Remove and return entities whose reap timeout elapsed.
    ///
    /// An entity expires when `last_seen + timeout <= now`.
    pub fn expire_reapable(&mut self, now: Instant, timeout: Duration) -> Vec<TrackedEntity> {
        let mut expired = Vec::new();
        self.entities.retain(|_key, entity| {
            if entity.last_seen + timeout <= now {
                expired.push(entity.clone());
                false
            } else {
                true
            }
        });
        if !expired.is_empty()
            && self.entities.capacity() > 1024
            && self.entities.capacity() > self.entities.len().saturating_mul(4)
        {
            self.entities.shrink_to(self.entities.len().max(64));
        }
        expired
    }

    /// Return a tracked entity by key.
    pub fn get(&self, key: &EntityKey) -> Option<&TrackedEntity> {
        self.entities.get(key)
    }

    /// Return the number of tracked entities.
    pub fn len(&self) -> usize {
        self.entities.len()
    }

    /// Return whether no entities are currently tracked.
    pub fn is_empty(&self) -> bool {
        self.entities.is_empty()
    }

    /// Iterate over all tracked entities.
    pub fn entities(&self) -> impl Iterator<Item = (&EntityKey, &TrackedEntity)> {
        self.entities.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dis_rs::enumerations::{EntityKind, ForceId, PlatformDomain};
    use dis_rs::model::{EntityId, EntityType};

    fn make_es(entity_id: u16) -> EntityState {
        EntityState {
            entity_id: EntityId::new(1, 2, entity_id),
            entity_type: EntityType::default()
                .with_kind(EntityKind::Platform)
                .with_domain(PlatformDomain::Air),
            force_id: ForceId::Other,
            ..Default::default()
        }
    }

    #[test]
    fn test_update_ignores_older_timestamps() {
        let mut registry = EntityRegistry::new();
        let es = make_es(42);
        let now = Instant::now();

        // Initial insert
        let event = registry.update(&es, 100, now);
        assert!(matches!(event, Some(RegistryEvent::Added(_))));

        // Older timestamp is ignored
        let event = registry.update(&es, 99, now);
        assert!(event.is_none());

        // Same timestamp is ignored
        let event = registry.update(&es, 100, now);
        assert!(event.is_none());

        // Newer timestamp is accepted
        let event = registry.update(&es, 101, now);
        assert!(matches!(event, Some(RegistryEvent::Updated(_))));

        let key = EntityKey::new(1, 2, 42);
        assert_eq!(registry.get(&key).unwrap().last_timestamp, 101);
    }

    #[test]
    fn test_update_handles_timestamp_wraparound() {
        let mut registry = EntityRegistry::new();
        let es = make_es(42);
        let now = Instant::now();

        // Insert near max u32
        let ts1 = u32::MAX - 5;
        registry.update(&es, ts1, now);

        // Newer timestamp that wraps around
        let ts2 = 5;
        let event = registry.update(&es, ts2, now);
        assert!(matches!(event, Some(RegistryEvent::Updated(_))));

        let key = EntityKey::new(1, 2, 42);
        assert_eq!(registry.get(&key).unwrap().last_timestamp, 5);

        // Older timestamp near max is now rejected
        let event = registry.update(&es, u32::MAX - 10, now);
        assert!(event.is_none());
    }

    #[test]
    fn test_update_handles_zero_timestamps() {
        let mut registry = EntityRegistry::new();
        let es = make_es(42);
        let now = Instant::now();

        let event = registry.update(&es, 0, now);
        assert!(matches!(event, Some(RegistryEvent::Added(_))));

        // Unsequenced updates (timestamp 0) should be accepted,
        // and last_seen updated.
        let event = registry.update(&es, 0, now);
        assert!(matches!(event, Some(RegistryEvent::Updated(_))));
        assert_eq!(
            registry.get(&EntityKey::new(1, 2, 42)).unwrap().last_seen,
            now
        );
    }

    #[test]
    fn test_update_enforces_max_entities_bound() {
        let mut registry = EntityRegistry::with_max_entities(2);
        let now = Instant::now();

        assert!(matches!(
            registry.update(&make_es(1), 10, now),
            Some(RegistryEvent::Added(_))
        ));
        assert!(matches!(
            registry.update(&make_es(2), 10, now),
            Some(RegistryEvent::Added(_))
        ));
        // Third distinct entity is rejected while at capacity
        assert!(registry.update(&make_es(3), 10, now).is_none());
        assert_eq!(registry.len(), 2);

        // Existing tracked entities still update normally
        assert!(matches!(
            registry.update(&make_es(1), 11, now),
            Some(RegistryEvent::Updated(_))
        ));
    }
}
