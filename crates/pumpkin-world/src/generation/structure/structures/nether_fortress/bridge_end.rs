use pumpkin_data::Block;
use pumpkin_util::{
    BlockDirection,
    math::block_box::BlockBox,
    random::{RandomGenerator, RandomImpl, legacy_rand::LegacyRand},
};

use crate::{
    ProtoChunk,
    generation::structure::{
        piece::StructurePieceType,
        structures::{
            StructurePiece, StructurePieceBase, StructurePiecesCollector,
            nether_fortress::NetherFortressPiece,
        },
    },
    world::WorldPortalExt,
};

/// Dead-end / terminator piece for the exterior bridge (5 × 10 × 8).
/// Generated randomly on each side and used as a fallback when no valid piece
/// can be placed.
pub struct BridgeEndPiece {
    pub piece: NetherFortressPiece,
    /// Seed used so the crumbling geometry is deterministic per world seed.
    pub seed: i32,
}

impl BridgeEndPiece {
    pub fn create(
        collector: &mut StructurePiecesCollector,
        random: &mut impl RandomImpl,
        x: i32,
        y: i32,
        z: i32,
        orientation: BlockDirection,
        chain_length: u32,
    ) -> Option<Box<dyn StructurePieceBase>> {
        let bbox = BlockBox::rotated(x, y, z, -1, -3, 0, 5, 10, 8, &orientation);
        if !NetherFortressPiece::is_in_bounds(&bbox) || collector.get_intersecting(&bbox).is_some()
        {
            return None;
        }

        let seed = random.next_i32();
        let mut piece = NetherFortressPiece::new(
            StructurePieceType::NetherFortressBridgeEnd,
            chain_length,
            bbox,
        );
        piece.piece.set_facing(Some(orientation));
        Some(Box::new(Self { piece, seed }))
    }

    fn geometry_random(&self) -> LegacyRand {
        // Java widens the signed nextInt() seed to a long.
        LegacyRand::from_seed(i64::from(self.seed) as u64)
    }
}

impl StructurePieceBase for BridgeEndPiece {
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
    fn get_structure_piece(&self) -> &StructurePiece {
        &self.piece.piece
    }

    fn get_structure_piece_mut(&mut self) -> &mut StructurePiece {
        &mut self.piece.piece
    }

    fn place(
        &mut self,
        chunk: &mut ProtoChunk,
        _block_registry: &dyn WorldPortalExt,
        _random: &mut RandomGenerator,
        _seed: i64,
        chunk_box: &BlockBox,
    ) {
        let bb = *chunk_box;
        let p = &self.piece.piece;
        let nb = Block::NETHER_BRICKS.default_state;

        // Use a seeded local random so geometry is deterministic.
        let mut rng = self.geometry_random();

        for i in 0..=4i32 {
            for j in 3..=4i32 {
                let k = rng.next_bounded_i32(8);
                p.fill_with_outline(chunk, &bb, false, i, j, 0, i, j, k, nb, nb);
            }
        }

        let k0 = rng.next_bounded_i32(8);
        p.fill_with_outline(chunk, &bb, false, 0, 5, 0, 0, 5, k0, nb, nb);

        let k1 = rng.next_bounded_i32(8);
        p.fill_with_outline(chunk, &bb, false, 4, 5, 0, 4, 5, k1, nb, nb);

        for i in 0..=4i32 {
            let j = rng.next_bounded_i32(5);
            p.fill_with_outline(chunk, &bb, false, i, 2, 0, i, 2, j, nb, nb);
        }

        for i in 0..=4i32 {
            for j in 0..=1i32 {
                let k = rng.next_bounded_i32(3);
                p.fill_with_outline(chunk, &bb, false, i, j, 0, i, j, k, nb, nb);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bridge_end_negative_seed_matches_java() {
        let mut random = LegacyRand::from_seed(0);
        let mut collector = StructurePiecesCollector::new();
        let piece = BridgeEndPiece::create(
            &mut collector,
            &mut random,
            0,
            64,
            0,
            BlockDirection::North,
            0,
        )
        .unwrap();
        let bridge = piece.as_any().downcast_ref::<BridgeEndPiece>().unwrap();
        let mut rng = bridge.geometry_random();

        // Java Random(0).nextInt() is -1155484576; the first ten
        // nextInt(8) calls after reseeding determine the bridge's middle rows.
        let lengths: [i32; 10] = std::array::from_fn(|_| rng.next_bounded_i32(8));
        assert_eq!(lengths, [4, 2, 0, 3, 7, 6, 7, 5, 6, 0]);
    }
}
