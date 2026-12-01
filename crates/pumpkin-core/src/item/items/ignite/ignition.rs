use crate::block::blocks::fire::FireBlockBase;
use crate::block::blocks::fire::fire::FireBlock;
use crate::world::World;
use pumpkin_data::game_event::GameEvent;
use pumpkin_data::sound::{Sound, SoundCategory};
use pumpkin_data::tag::Taggable;
use pumpkin_data::{Block, BlockStateId, tag};
use pumpkin_util::math::position::BlockPos;
use pumpkin_world::world::BlockFlags;
use rand::RngExt;
use std::sync::Arc;

pub struct Ignition;

impl Ignition {
    /// Lights a fixture or places native fire at exactly this loaded position.
    /// Does not consume an item or invent a player for non-player ignition.
    pub fn ignite_at(world: &Arc<World>, pos: BlockPos, volume: f32) -> bool {
        if !volume.is_finite() || !(0.0..=4.0).contains(&volume) {
            return false;
        }
        let Some(expected) = world.get_block_state_id_if_loaded(&pos) else {
            return false;
        };
        let block = Block::from_state_id(expected);
        let old = pumpkin_data::BlockState::from_id(expected);
        let fixture = can_be_lit(block, expected);
        let state = if let Some(state) = fixture {
            state
        } else if old.is_air() && FireBlockBase::can_place_at(world, &pos) {
            let fire = FireBlockBase::get_fire_type(world, &pos);
            FireBlock.get_state_for_position(world, &fire, &pos)
        } else if !old.is_air()
            && old.replaceable()
            && !old.has_block_entity()
            && block != &Block::FIRE
            && block != &Block::SOUL_FIRE
            && block != &Block::NETHER_PORTAL
            && pumpkin_data::fluid::Fluid::fluid_state_of(expected)
                .1
                .is_empty
            && world
                .get_block_state(&pos.down())
                .is_side_solid(pumpkin_data::BlockDirection::Up)
        {
            Block::FIRE.default_state.id
        } else {
            return false;
        };
        if let Some(server) = world.server.upgrade() {
            let event = crate::plugin::api::events::block::block_ignite::BlockIgniteEvent::new(
                pos,
                &Block::FIRE,
                None,
            );
            if server
                .plugin_manager
                .fire_blocking(&server, event)
                .cancelled
            {
                return false;
            }
        }
        if world
            .set_block_state_if(&pos, state, BlockFlags::NOTIFY_ALL, |current| {
                current == expected && current != state
            })
            .is_none()
        {
            return false;
        }
        world.play_sound_fine(
            Sound::ItemFlintandsteelUse,
            SoundCategory::Blocks,
            &pos.to_centered_f64(),
            volume,
            rand::rng().random::<f32>().mul_add(0.4, 0.8),
        );
        let event = if fixture.is_some() {
            GameEvent::BlockChange
        } else {
            GameEvent::BlockPlace
        };
        world.emit_game_event(event.name(), pos.to_f64());
        true
    }

    /// Lights `block` at `location` itself if it can be lit (campfires, candles, candle
    /// cakes), otherwise places a fire block at `fire_pos`.
    pub fn ignite_block<F>(
        ignite_logic: F,
        world: &Arc<World>,
        location: BlockPos,
        fire_pos: BlockPos,
        block: &Block,
    ) -> bool
    where
        F: FnOnce(Arc<World>, BlockPos, BlockStateId),
    {
        let fire_block = FireBlockBase::get_fire_type(world, &fire_pos);

        let state_id = world.get_block_state_id(&location);

        if let Some(new_state_id) = can_be_lit(block, state_id) {
            ignite_logic(world.clone(), location, new_state_id);
            return true;
        }

        let state_id = FireBlock.get_state_for_position(world, &fire_block, &fire_pos);
        if FireBlockBase::can_place_at(world, &fire_pos) {
            ignite_logic(world.clone(), fire_pos, state_id);
            return true;
        }

        false
    }
}

fn can_be_lit(block: &Block, state_id: BlockStateId) -> Option<BlockStateId> {
    // Vanilla only lights the clicked block itself for campfires, candles and candle cakes.
    // See `CampfireBlock::canLight`, `CandleBlock::canLight` and `CandleCakeBlock::canLight`.
    // Everything else that merely carries a `lit` property (furnaces, redstone lamps, copper
    // bulbs, ...) must fall through to placing a fire block instead.
    if !block.has_tag(&tag::Block::MINECRAFT_CAMPFIRES)
        && !block.has_tag(&tag::Block::MINECRAFT_CANDLES)
        && !block.has_tag(&tag::Block::MINECRAFT_CANDLE_CAKES)
    {
        return None;
    }

    if state_id.is_waterlogged()
        || block.get_property(state_id, pumpkin_data::PropertyKey::Lit)
            != Some(pumpkin_data::Property::Lit(false))
    {
        return None;
    }
    block.with_property(state_id, pumpkin_data::Property::Lit(true))
}
