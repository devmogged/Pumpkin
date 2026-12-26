use std::sync::{Arc, Weak};

use pumpkin_data::entity::EntityType;

use super::track_target::TrackTargetGoal;
use super::{Controls, Goal};
use crate::entity::EntityBase;
use crate::entity::ai::target_predicate::TargetPredicate;
use crate::entity::mob::Mob;
use crate::entity::passive::villager::VillagerEntity;
use crate::plugin::api::events::entity::entity_target::TargetReason;

const ATTACK_TARGETING_RANGE: f64 = 64.0;
const SCAN_RADIUS_XZ: f64 = 10.0;
const SCAN_RADIUS_Y: f64 = 8.0;
const REPUTATION_TO_DEFEND: i32 = -100;

pub struct DefendVillageTargetGoal {
    track_target_goal: TrackTargetGoal,
    potential_target: Option<Weak<dyn EntityBase>>,
    attack_targeting: TargetPredicate,
}

impl DefendVillageTargetGoal {
    #[must_use]
    pub fn new() -> Box<Self> {
        Box::new(Self {
            track_target_goal: TrackTargetGoal::new(false, true),
            potential_target: None,
            attack_targeting: TargetPredicate::create_attackable()
                .set_base_max_distance(ATTACK_TARGETING_RANGE),
        })
    }
}

impl Goal for DefendVillageTargetGoal {
    fn can_start(&mut self, mob: &dyn Mob) -> bool {
        let entity = mob.get_entity();
        let world = entity.world.load_full();
        if !world.players.load().is_empty() {
            let area =
                entity
                    .bounding_box
                    .load()
                    .expand(SCAN_RADIUS_XZ, SCAN_RADIUS_Y, SCAN_RADIUS_XZ);
            let mut attackable_players = world.get_players_at_box(&area);
            attackable_players.retain(|player| {
                self.attack_targeting
                    .test(&world, Some(mob), player.as_ref())
            });

            if !attackable_players.is_empty() {
                let villagers =
                    world.get_entities_of_type_at_box(&area, |ty| ty == &EntityType::VILLAGER);
                for villager_entity in &villagers {
                    let Some(villager) = villager_entity
                        .get_mob()
                        .and_then(|villager| villager.cast_any().downcast_ref::<VillagerEntity>())
                    else {
                        continue;
                    };
                    if let Some(player) = attackable_players.iter().rev().find(|player| {
                        villager.get_player_reputation(player) <= REPUTATION_TO_DEFEND
                    }) && self
                        .attack_targeting
                        .test(&world, Some(mob), villager_entity.as_ref())
                    {
                        let player_base: Arc<dyn EntityBase> = player.clone();
                        self.potential_target = Some(Arc::downgrade(&player_base));
                    }
                }
            }
        }

        self.potential_target
            .as_ref()
            .and_then(Weak::upgrade)
            .is_some_and(|target| {
                target
                    .get_player()
                    .is_none_or(|player| !player.is_spectator() && !player.is_creative())
            })
    }

    fn should_continue(&mut self, mob: &dyn Mob) -> bool {
        self.track_target_goal.should_continue(mob)
    }

    fn start(&mut self, mob: &dyn Mob) {
        self.track_target_goal.start_targeting(
            mob,
            self.potential_target.as_ref().and_then(Weak::upgrade),
            TargetReason::Unknown,
        );
        self.track_target_goal.start(mob);
    }

    fn stop(&mut self, mob: &dyn Mob) {
        self.potential_target = None;
        self.track_target_goal.stop(mob);
    }

    fn controls(&self) -> Controls {
        self.track_target_goal.controls()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entity::Entity;
    use crate::entity::ai::test_support::{java_sound_recipient, server};
    use crate::entity::passive::iron_golem::IronGolemEntity;
    use crate::entity::passive::villager::GossipType;
    use pumpkin_data::Block;
    use pumpkin_util::GameMode;
    use pumpkin_util::math::position::BlockPos;
    use pumpkin_util::math::vector2::Vector2;
    use pumpkin_util::math::vector3::Vector3;
    use pumpkin_world::chunk::ChunkData;
    use pumpkin_world::world::BlockFlags;

    fn clear_box(world: &Arc<crate::world::World>, min: (i32, i32, i32), max: (i32, i32, i32)) {
        for cx in (min.0 >> 4)..=(max.0 >> 4) {
            for cz in (min.2 >> 4)..=(max.2 >> 4) {
                world
                    .level
                    .loaded_chunks
                    .insert(Vector2::new(cx, cz), ChunkData::empty_sync(cx, cz));
            }
        }
        let air = Block::AIR.default_state.id;
        for x in min.0..=max.0 {
            for y in min.1..=max.1 {
                for z in min.2..=max.2 {
                    world.set_block_state(&BlockPos::new(x, y, z), air, BlockFlags::empty());
                }
            }
        }
    }

    #[tokio::test]
    async fn selects_hated_survival_player_and_respects_creative_and_existing_target() {
        let folder = tempfile::tempdir().expect("tempdir");
        let srv = server(&folder).await.expect("test server");
        let world = srv.worlds.load()[0].clone();
        clear_box(&world, (-4, 63, -4), (8, 70, 4));

        let golem = IronGolemEntity::new(Entity::new(
            world.clone(),
            Vector3::new(0.5, 64.0, 0.5),
            &EntityType::IRON_GOLEM,
        ));
        let villager = VillagerEntity::new(Entity::new(
            world.clone(),
            Vector3::new(3.5, 64.0, 0.5),
            &EntityType::VILLAGER,
        ));
        world.spawn_entity(villager.clone());

        let mut goal = DefendVillageTargetGoal::new();
        // No players present -> cannot start.
        assert!(!goal.can_start(golem.as_ref()));

        let (player, _peer) = java_sound_recipient(&srv, &world, "suspect").expect("test player");
        player
            .living_entity
            .entity
            .set_pos(Vector3::new(2.5, 64.0, 0.5));
        // Neutral reputation -> cannot start.
        assert!(!goal.can_start(golem.as_ref()));

        // Negative reputation <= -100 -> selects player.
        villager.gossips.lock().unwrap().add(
            player.get_entity().entity_uuid,
            GossipType::MajorNegative,
            100,
        );
        assert!(goal.can_start(golem.as_ref()));
        let selected = goal.potential_target.as_ref().and_then(Weak::upgrade);
        assert_eq!(
            selected.map(|e| e.get_entity().entity_id),
            Some(player.get_entity().entity_id)
        );

        // Moving the player far away still preserves the already-chosen valid potential_target.
        player
            .living_entity
            .entity
            .set_pos(Vector3::new(100.0, 64.0, 100.0));
        assert!(goal.can_start(golem.as_ref()));

        // Switching the player to Creative causes can_start to return false.
        player.gamemode.store(GameMode::Creative);
        assert!(!goal.can_start(golem.as_ref()));
    }
}
