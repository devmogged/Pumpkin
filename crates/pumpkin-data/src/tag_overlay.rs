//! Tag memberships that datapacks add on top of the generated vanilla tags, including the ones in
//! each mod's `data/`. Tag checks in [`crate::tag::Taggable`] consult them.

use std::collections::HashMap;
use std::sync::RwLock;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::tag::{RegistryKey, get_tag_ids};

type Memberships = HashMap<(RegistryKey, u16), Box<[Box<str>]>>;
type BlockTags = HashMap<String, Vec<u16>>;

struct Overlay {
    memberships: Memberships,
    block_tags: BlockTags,
    removed: HashMap<(RegistryKey, u16), Vec<String>>,
}

static ACTIVE: AtomicBool = AtomicBool::new(false);
static EXTRA: RwLock<Option<Overlay>> = RwLock::new(None);
static ITEM_TAGS: RwLock<Option<HashMap<String, Vec<u16>>>> = RwLock::new(None);

/// Publishes complete item tag memberships, including empty and replaced tags.
pub fn set_item_tags(tags: Option<HashMap<String, Vec<u16>>>) {
    *ITEM_TAGS
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = tags;
}

fn generated_item_tag_ids(tag: &str) -> Option<&'static [u16]> {
    get_tag_ids(RegistryKey::Item, tag).or_else(|| {
        tag.strip_prefix("minecraft:")
            .and_then(|name| get_tag_ids(RegistryKey::Item, name))
    })
}

/// Resolves an item tag from the latest datapack snapshot, or vanilla before loading.
#[must_use]
pub fn item_tag_ids(tag: &str) -> Option<Vec<u16>> {
    let tags = ITEM_TAGS
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    match tags.as_ref() {
        Some(tags) => tags.get(tag).cloned(),
        None => generated_item_tag_ids(tag).map(<[u16]>::to_vec),
    }
}

/// Tests effective item membership without copying the tag's IDs.
#[must_use]
pub fn item_tag_contains(tag: &str, id: u16) -> bool {
    let tags = ITEM_TAGS
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    match tags.as_ref() {
        Some(tags) => tags
            .get(tag)
            .is_some_and(|ids| ids.binary_search(&id).is_ok()),
        None => generated_item_tag_ids(tag).is_some_and(|ids| ids.contains(&id)),
    }
}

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
