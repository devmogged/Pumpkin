//! Logical managed storage counts. Native player, cursor and wire stacks remain
//! ordinary `ItemStack` values; a projection is never the authoritative count.
use pumpkin_data::item_stack::ItemStack;
use pumpkin_nbt::compound::NbtCompound;

#[derive(Clone)]
pub struct WideStack {
    template: ItemStack,
    count: u32,
}

impl WideStack {
    #[must_use]
    pub fn empty() -> Self {
        Self {
            template: ItemStack::EMPTY.clone(),
            count: 0,
        }
    }

    /// Create a logical stack from an ordinary item template and exact count.
    #[must_use]
    pub fn new(template: &ItemStack, count: u32) -> Option<Self> {
        if count == 0 {
            return Some(Self::empty());
        }
        if template.is_empty() || template.get_max_stack_size() == 0 {
            return None;
        }
        Some(Self {
            template: template.copy_with_count(1),
            count,
        })
    }

    #[must_use]
    pub const fn count(&self) -> u32 {
        self.count
    }

    #[must_use]
    pub const fn template(&self) -> &ItemStack {
        &self.template
    }

    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// A zero limit selects the native item's maximum.
    #[must_use]
    pub fn capacity(&self, limit: u32) -> u32 {
        if limit == 0 {
            u32::from(self.template.get_max_stack_size())
        } else {
            limit
        }
    }

    #[must_use]
    pub fn fits(&self, limit: u32) -> bool {
        self.is_empty() || self.count <= self.capacity(limit)
    }

    #[must_use]
    pub fn matches(&self, other: &ItemStack) -> bool {
        !self.is_empty() && !other.is_empty() && self.template.are_items_and_components_equal(other)
    }

    #[must_use]
    pub fn same(&self, other: &Self) -> bool {
        self.count == other.count && (self.is_empty() || self.matches(&other.template))
    }

    /// Display at most a native stack. Never use this count as a persistence preimage.
    #[must_use]
    pub fn project(&self) -> ItemStack {
        if self.is_empty() {
            return ItemStack::EMPTY.clone();
        }
        self.template.copy_with_count(
            self.count
                .min(u32::from(self.template.get_max_stack_size())) as u8,
        )
    }

    /// Insert from a native source, debiting only what fits, with no count overflow.
    pub fn insert(&mut self, source: &mut ItemStack, requested: u8, limit: u32) -> u8 {
        if source.is_empty() || (!self.is_empty() && !self.matches(source)) {
            return 0;
        }
        let capacity = if limit == 0 {
            u32::from(source.get_max_stack_size())
        } else {
            limit
        };
        let accepted = u32::from(requested.min(source.item_count))
            .min(capacity.saturating_sub(self.count)) as u8;
        if accepted == 0 {
            return 0;
        }
        if self.is_empty() {
            self.template = source.copy_with_count(1);
        }
        self.count += u32::from(accepted);
        source.decrement(accepted);
        if source.is_empty() {
            *source = ItemStack::EMPTY.clone();
        }
        accepted
    }

    /// A withdrawal can never put an oversized count in a native destination.
    pub fn take(&mut self, requested: u32) -> ItemStack {
        let amount = requested
            .min(self.count)
            .min(u32::from(self.template.get_max_stack_size()));
        if amount == 0 {
            return ItemStack::EMPTY.clone();
        }
        let result = self.template.copy_with_count(amount as u8);
        self.count -= amount;
        if self.is_empty() {
            *self = Self::empty();
        }
        result
    }

    /// Atomically exchange a whole logical slot and a native stack. A swap
    /// requiring an oversized native destination is refused, not truncated.
    pub fn swap_native(&mut self, other: &mut ItemStack, limit: u32) -> bool {
        if self.count > u32::from(self.template.get_max_stack_size())
            || other.item_count > other.get_max_stack_size()
        {
            return false;
        }
        let Some(replacement) = Self::new(other, u32::from(other.item_count)) else {
            return false;
        };
        if !replacement.fits(limit) {
            return false;
        }
        *other = self.project();
        *self = replacement;
        true
    }

    /// Managed-storage NBT only: ordinary `ItemStack` shape with an exact int
    /// count, or a long when the count exceeds `i32::MAX`. Never pass it into
    /// vanilla `ItemStack` decoding before replacing count with one.
    #[must_use]
    pub fn to_nbt(&self) -> Option<NbtCompound> {
        let mut nbt = self.template.to_nbt()?;
        if let Ok(count) = i32::try_from(self.count) {
            nbt.put_int("count", count);
        } else {
            nbt.put_long("count", i64::from(self.count));
        }
        Some(nbt)
    }

    #[must_use]
    pub fn from_nbt(nbt: &NbtCompound) -> Option<Self> {
        let count = if nbt.get("count").is_none() {
            1
        } else {
            u32::try_from(
                nbt.get_long("count")
                    .or_else(|| nbt.get_int("count").map(i64::from))?,
            )
            .ok()?
        };
        if count == 0 {
            return None;
        }
        let mut template = nbt.clone();
        template.put_int("count", 1);
        Self::new(&ItemStack::read_item_stack(&template)?, count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pumpkin_data::item::Item;

    #[test]
    fn exact_counts_survive_projection_and_nbt() {
        let item = ItemStack::new(1, &Item::DIAMOND);
        for count in [1, 64, 255, 1024, u32::MAX] {
            let stack = WideStack::new(&item, count).unwrap();
            assert_eq!(stack.project().item_count, count.min(64) as u8);
            assert!(stack.same(&WideStack::from_nbt(&stack.to_nbt().unwrap()).unwrap()));
        }
        let mut bad = item.to_nbt().unwrap();
        bad.put_long("count", i64::from(u32::MAX) + 1);
        assert!(WideStack::from_nbt(&bad).is_none());
        bad.put_int("count", -1);
        assert!(WideStack::from_nbt(&bad).is_none());
    }

    #[test]
    fn transfers_conserve_count_at_u32_boundary_and_native_limit() {
        let mut source = ItemStack::new(16, &Item::ENDER_PEARL);
        let mut wide = WideStack::new(&source, u32::MAX - 5).unwrap();
        assert_eq!(wide.insert(&mut source, 16, u32::MAX), 5);
        assert_eq!(source.item_count, 11);
        assert_eq!(wide.count(), u32::MAX);
        assert_eq!(wide.insert(&mut source, 11, u32::MAX), 0);
        assert_eq!(wide.take(u32::MAX).item_count, 16);
        assert_eq!(wide.count(), u32::MAX - 16);
        assert!(!wide.fits(1024));
        assert!(!wide.swap_native(&mut source, u32::MAX));
        assert_eq!(source.item_count, 11);
    }

    #[test]
    fn native_swap_and_incompatible_insert_are_atomic() {
        let mut diamond = ItemStack::new(64, &Item::DIAMOND);
        let mut pearl = ItemStack::new(12, &Item::ENDER_PEARL);
        let mut slot = WideStack::empty();
        assert_eq!(slot.insert(&mut diamond, 64, 1024), 64);
        assert!(diamond.is_empty());
        assert_eq!(slot.insert(&mut pearl, 12, 1024), 0);
        assert!(!slot.swap_native(&mut pearl, 10));
        assert_eq!(pearl.item_count, 12);
        assert_eq!(slot.count(), 64);
        assert!(slot.swap_native(&mut pearl, 0));
        assert_eq!(pearl.item_count, 64);
        assert_eq!(slot.count(), 12);
        assert_eq!(slot.take(12).item_count, 12);
        assert!(slot.is_empty());
    }
}
