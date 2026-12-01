//! Terrain queries for callers with collision boxes independent of an entity.

use pumpkin_data::{BlockStateId, fluid::Fluid};
use pumpkin_util::math::{boundingbox::BoundingBox, position::BlockPos, vector3::Vector3};

use super::World;

/// Block collision and water intersecting one world-space box.
#[derive(Debug, Default)]
pub struct LoadedVolume {
    pub blocked: bool,
    pub water_volume: f64,
    pub water_surface: Option<f64>,
}

const MAX_SCAN_CELLS: i64 = 32_768;

impl World {
    /// Query native collision shapes and fluid heights without loading chunks.
    /// None means the box is invalid, excessive, or touches unavailable terrain.
    /// The predicate excludes selected blocks from collision only, not water.
    pub fn loaded_volume(
        &self,
        bounds: BoundingBox,
        ignore_collision: impl Fn(BlockStateId) -> bool,
    ) -> Option<LoadedVolume> {
        let (min, max) = scan_bounds(&bounds)?;
        if bounds.min.y < f64::from(self.get_bottom_y())
            || bounds.max.y > f64::from(self.get_top_y()) + 1.0
        {
            return None;
        }
        if !self.has_chunks_at(min.0.x, min.0.z, max.0.x, max.0.z) {
            return None;
        }
        let min = BlockPos::new(min.0.x, min.0.y.max(self.get_bottom_y()), min.0.z);
        let max = BlockPos::new(max.0.x, max.0.y.min(self.get_top_y()), max.0.z);
        let mut result = LoadedVolume::default();
        for pos in BlockPos::iterate(min, max) {
            let id = self.get_block_state_id_if_loaded(&pos)?;
            if !result.blocked && !ignore_collision(id) {
                result.blocked = id
                    .to_state()
                    .get_block_collision_shapes_at(&pos)
                    .any(|shape| shape.at_pos(pos).intersects(&bounds));
            }
            let origin = Vector3::new(
                f64::from(pos.0.x),
                f64::from(pos.0.y),
                f64::from(pos.0.z),
            );
            let cell = BoundingBox {
                min: origin,
                max: origin.add_raw(1.0, 1.0, 1.0),
            };
            if !cell.intersects(&bounds) {
                continue;
            }
            let (fluid, state) = Fluid::fluid_state_of(id);
            if state.is_empty || !fluid.matches_type(&Fluid::WATER) {
                continue;
            }
            let above = if pos.0.y == self.get_top_y() {
                false
            } else {
                let above = self.get_block_state_id_if_loaded(&pos.up())?;
                fluid.matches_type(Fluid::of_block_state(above))
            };
            let surface = origin.y + if above { 1.0 } else { f64::from(state.height) };
            let water = BoundingBox {
                min: origin,
                max: Vector3::new(cell.max.x, surface, cell.max.z),
            };
            let volume = overlap_volume(&bounds, &water);
            if volume > 0.0 {
                result.water_volume += volume;
                result.water_surface = Some(
                    result.water_surface.map_or(surface, |old| old.max(surface)),
                );
            }
        }
        Some(result)
    }
}

fn scan_bounds(bounds: &BoundingBox) -> Option<(BlockPos, BlockPos)> {
    let min = [bounds.min.x, bounds.min.y, bounds.min.z];
    let max = [bounds.max.x, bounds.max.y, bounds.max.z];
    if min.iter().zip(max).any(|(&lo, hi)| {
        !lo.is_finite()
            || !hi.is_finite()
            || lo >= hi
            || lo < -30_000_000.0
            || hi > 30_000_000.0
    }) {
        return None;
    }
    // Match no_block_collision: a neighboring block can extend into the box.
    let min = bounds.min_block_pos().offset(Vector3::new(-1, -1, -1));
    let max = bounds.max_block_pos().offset(Vector3::new(1, 1, 1));
    let count = i64::from(max.0.x - min.0.x + 1)
        .checked_mul(i64::from(max.0.y - min.0.y + 1))?
        .checked_mul(i64::from(max.0.z - min.0.z + 1))?;
    (count <= MAX_SCAN_CELLS).then_some((min, max))
}

fn overlap_volume(a: &BoundingBox, b: &BoundingBox) -> f64 {
    (a.max.x.min(b.max.x) - a.min.x.max(b.min.x)).max(0.0)
        * (a.max.y.min(b.max.y) - a.min.y.max(b.min.y)).max(0.0)
        * (a.max.z.min(b.max.z) - a.min.z.max(b.min.z)).max(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bounds(min: [f64; 3], max: [f64; 3]) -> BoundingBox {
        BoundingBox {
            min: Vector3::new(min[0], min[1], min[2]),
            max: Vector3::new(max[0], max[1], max[2]),
        }
    }

    #[test]
    fn shallow_water_and_touching_faces() {
        let water = bounds([0.0, 0.0, 0.0], [1.0, 0.5, 1.0]);
        let hull = bounds([0.5, 0.25, 0.0], [1.5, 1.25, 1.0]);
        assert_eq!(overlap_volume(&hull, &water), 0.125);
        let above = bounds([0.0, 0.5, 0.0], [1.0, 1.0, 1.0]);
        assert_eq!(overlap_volume(&above, &water), 0.0);
    }

    #[test]
    fn bounds_cover_overhanging_blocks_and_reject_excessive_queries() {
        let mast = bounds([-0.25, 64.0, 15.75], [0.25, 76.0, 16.25]);
        let (min, max) = scan_bounds(&mast).unwrap();
        assert_eq!(min, BlockPos::new(-2, 63, 14));
        assert_eq!(max, BlockPos::new(1, 76, 17));
        assert!(scan_bounds(&bounds([0.0; 3], [1000.0; 3])).is_none());
        assert!(scan_bounds(&bounds([f64::NAN; 3], [1.0; 3])).is_none());
    }
}
