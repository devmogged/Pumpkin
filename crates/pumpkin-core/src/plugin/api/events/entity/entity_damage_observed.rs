use pumpkin_macros::Event;

use super::EntityDamageEvent;

/// Observation of an attempted living hit before native invulnerability checks.
#[derive(Event, Clone)]
pub struct EntityDamageObservedEvent {
    pub hit: EntityDamageEvent,
}
