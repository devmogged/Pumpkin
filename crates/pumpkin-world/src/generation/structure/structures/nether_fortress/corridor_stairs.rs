use pumpkin_data::{
    Block,
    block_properties::{HorizontalFacing, OakFenceLikeProperties, WhiteWoolStairsLikeProperties},
};
use pumpkin_util::{BlockDirection, math::block_box::BlockBox, random::RandomGenerator};

use crate::{
    ProtoChunk,
    generation::structure::{
        piece::StructurePieceType,
        structures::{
            StructurePiece, StructurePieceBase, StructurePiecesCollector, WorldPortalExt,
            nether_fortress::NetherFortressPiece,
        },
    },
};

/// Descending interior corridor staircase (5 × 14 × 10).
pub struct CorridorStairsPiece {
    pub piece: NetherFortressPiece,
}

impl CorridorStairsPiece {
    pub fn create(
        collector: &mut StructurePiecesCollector,
        x: i32,
        y: i32,
        z: i32,
        orientation: BlockDirection,
        chain_length: u32,
    ) -> Option<Box<dyn StructurePieceBase>> {
        // Offset: -1 left/right, -7 height (deep stairs), 14 tall, 10 long
        let bbox = BlockBox::rotated(x, y, z, -1, -7, 0, 5, 14, 10, &orientation);
        if !NetherFortressPiece::is_in_bounds(&bbox) || collector.get_intersecting(&bbox).is_some()
        {
            return None;
        }

        let mut piece = NetherFortressPiece::new(
            StructurePieceType::NetherFortressCorridorStairs,
            chain_length,
            bbox,
        );
        piece.piece.set_facing(Some(orientation));
        Some(Box::new(Self { piece }))
    }
}

impl StructurePieceBase for CorridorStairsPiece {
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
        let air = Block::AIR.default_state;

        // Stair block facing south (going deeper into the structure)
        let mut stair_props = WhiteWoolStairsLikeProperties::default(&Block::NETHER_BRICK_STAIRS);
        stair_props.facing = HorizontalFacing::South;
        let stair =
            pumpkin_data::BlockState::from_id(stair_props.to_state_id(&Block::NETHER_BRICK_STAIRS));

        let fence = |north: bool, south: bool| {
            let mut props = OakFenceLikeProperties::default(&Block::NETHER_BRICK_FENCE);
            props.north = north;
            props.south = south;
            pumpkin_data::BlockState::from_id(props.to_state_id(&Block::NETHER_BRICK_FENCE))
        };
        let f_ns = fence(true, true);

        for i in 0..=9i32 {
            let j = 1.max(7 - i);
            // Java uses the larger of the two roof heights, capped at 13.
            let k = (j + 5).max(14 - i).min(13);
            let l = i;

            // Solid base
            p.fill_with_outline(chunk, &bb, false, 0, 0, i, 4, j, i, nb, nb);

            // Air interior
            p.fill_with_outline(chunk, &bb, false, 1, j + 1, i, 3, k - 1, i, air, air);

            // Stair treads (only for the descending section)
            if i <= 6 {
                p.add_block(chunk, stair, 1, j + 1, i, &bb);
                p.add_block(chunk, stair, 2, j + 1, i, &bb);
                p.add_block(chunk, stair, 3, j + 1, i, &bb);
            }

            // Ceiling row
            p.fill_with_outline(chunk, &bb, false, 0, k, i, 4, k, i, nb, nb);

            // Side walls
            p.fill_with_outline(chunk, &bb, false, 0, j + 1, i, 0, k - 1, i, nb, nb);
            p.fill_with_outline(chunk, &bb, false, 4, j + 1, i, 4, k - 1, i, nb, nb);

            // Fence railings every 2 slices
            if (i & 1) == 0 {
                p.fill_with_outline(chunk, &bb, false, 0, j + 2, i, 0, j + 3, i, f_ns, f_ns);
                p.fill_with_outline(chunk, &bb, false, 4, j + 2, i, 4, j + 3, i, f_ns, f_ns);
            }

            // Fill downwards beneath each slice
            for m in 0..=4i32 {
                p.fill_downwards(chunk, nb, m, -1, l, &bb);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::generation::{get_world_gen, proto_chunk_test::stage_parity::TestBlockRegistry};
    use pumpkin_data::{BlockId, dimension::Dimension};
    use pumpkin_util::{random::legacy_rand::LegacyRand, world_seed::Seed};

    #[test]
    fn corridor_stairs_match_java_ceiling_and_interior() {
        let generator = get_world_gen(
            Seed(0),
            Dimension::THE_NETHER,
            false,
            Vec::new(),
            String::new(),
        );
        let mut chunk = ProtoChunk::new(0, 0, &generator);
        let chunk_box = BlockBox::new(0, 0, 0, 15, 127, 15);
        let mut random = RandomGenerator::Legacy(LegacyRand::from_seed(0));
        let mut piece = NetherFortressPiece::new(
            StructurePieceType::NetherFortressCorridorStairs,
            0,
            BlockBox::new(2, 40, 2, 6, 53, 11),
        );
        piece.piece.set_facing(Some(BlockDirection::South));
        let mut stairs = CorridorStairsPiece { piece };
        stairs.place(&mut chunk, &TestBlockRegistry, &mut random, 0, &chunk_box);

        // Java 26.3 CastleCorridorStairsPiece.postProcess, ten local z slices.
        let floor = [7, 6, 5, 4, 3, 2, 1, 1, 1, 1];
        let ceiling = [13, 13, 12, 11, 10, 9, 8, 7, 6, 6];
        for (z, (j, k)) in floor.into_iter().zip(ceiling).enumerate() {
            let z = z as i32;
            for x in 0..5 {
                for y in 0..=k {
                    let expected = if y <= j || y == k {
                        BlockId::NETHER_BRICKS
                    } else if x == 0 || x == 4 {
                        if z % 2 == 0 && (j + 2..=j + 3).contains(&y) {
                            BlockId::NETHER_BRICK_FENCE
                        } else {
                            BlockId::NETHER_BRICKS
                        }
                    } else if z <= 6 && y == j + 1 {
                        BlockId::NETHER_BRICK_STAIRS
                    } else {
                        BlockId::AIR
                    };
                    let actual = stairs.piece.piece.get_block_at(&chunk, x, y, z, &chunk_box);
                    assert_eq!(actual.id.to_block_id(), expected, "local ({x}, {y}, {z})");
                }
            }
        }
    }
}
