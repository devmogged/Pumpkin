//! Tag memberships that datapacks add on top of the generated vanilla tags, including the ones in
//! each mod's `data/`. Tag checks in [`crate::tag::Taggable`] consult them.

use std::collections::HashMap;
use std::sync::RwLock;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::tag::RegistryKey;

type Memberships = HashMap<(RegistryKey, u16), Box<[Box<str>]>>;
type BlockTags = HashMap<String, Vec<u16>>;

struct Overlay {
    memberships: Memberships,
    block_tags: BlockTags,
    removed: HashMap<(RegistryKey, u16), Vec<String>>,
}

static ACTIVE: AtomicBool = AtomicBool::new(false);
static EXTRA: RwLock<Option<Overlay>> = RwLock::new(None);

/// Replaces the added memberships: for each registry entry, the full names (`namespace:path`) of
/// the tags it joins beyond the generated ones.
pub fn set(memberships: HashMap<(RegistryKey, u16), Vec<String>>, block_tags: BlockTags) {
    set_with_removals(memberships, block_tags, HashMap::new());
}

/// Publishes additions and removals against the generated memberships together.
pub fn set_with_removals(
    memberships: HashMap<(RegistryKey, u16), Vec<String>>,
    block_tags: BlockTags,
    removed: HashMap<(RegistryKey, u16), Vec<String>>,
) {
    let memberships: Memberships = memberships
        .into_iter()
        .map(|(entry, tags)| {
            (
                entry,
                tags.into_iter().map(String::into_boxed_str).collect(),
            )
        })
        .collect();
    let active = !memberships.is_empty() || !removed.is_empty();
    *EXTRA
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(Overlay {
        memberships,
        block_tags,
        removed,
    });
    ACTIVE.store(active, Ordering::Release);
}

/// Whether a datapack removed a generated membership.
#[must_use]
pub fn is_removed(key: RegistryKey, id: u16, tag: &str) -> bool {
    if !ACTIVE.load(Ordering::Acquire) {
        return false;
    }
    EXTRA
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .as_ref()
        .and_then(|overlay| overlay.removed.get(&(key, id)))
        .is_some_and(|tags| tags.iter().any(|t| t == tag))
}

/// Whether a datapack added entry `id` of `key` to `tag` (`namespace:path`).
#[must_use]
pub fn contains(key: RegistryKey, id: u16, tag: &str) -> bool {
    if !ACTIVE.load(Ordering::Acquire) {
        return false;
    }
    EXTRA
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .as_ref()
        .and_then(|overlay| overlay.memberships.get(&(key, id)))
        .is_some_and(|tags| tags.iter().any(|t| **t == *tag))
}

/// The entries of `key` that datapacks added to `tag` (`namespace:path`), in ID order.
#[must_use]
pub fn members(key: RegistryKey, tag: &str) -> Vec<u16> {
    if !ACTIVE.load(Ordering::Acquire) {
        return Vec::new();
    }
    let mut ids: Vec<u16> = EXTRA
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .as_ref()
        .map(|overlay| {
            overlay
                .memberships
                .iter()
                .filter(|((entry_key, _), tags)| {
                    *entry_key == key && tags.iter().any(|t| **t == *tag)
                })
                .map(|((_, id), _)| *id)
                .collect()
        })
        .unwrap_or_default();
    ids.sort_unstable();
    ids
}

/// Resolved runtime block tag, including known empty tags. Absent tags may be
/// looked up in generated data when no datapack snapshot has been published.
#[must_use]
pub fn block_tag_ids(tag: &str) -> Option<Vec<u16>> {
    EXTRA
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .as_ref()
        .and_then(|overlay| overlay.block_tags.get(tag).cloned())
}
