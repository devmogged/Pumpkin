//! Banner pattern IDs and tags shared by inventory selection and network codecs.
//! The server installs its initial synced registry before accepting connections.
use std::{
    collections::BTreeMap,
    sync::{LazyLock, OnceLock},
};

pub struct BannerRegistry {
    names: Vec<String>,
    tags: BTreeMap<String, Vec<u16>>,
    loom_items: Vec<u16>,
}

impl BannerRegistry {
    #[must_use]
    pub fn new(names: Vec<String>, tags: BTreeMap<String, Vec<u16>>, loom_items: Vec<u16>) -> Self {
        Self {
            names: names.into_iter().map(|name| normalize(&name)).collect(),
            tags,
            loom_items,
        }
    }

    #[must_use]
    pub fn raw_id(&self, name: &str) -> Option<u32> {
        let name = normalize(name);
        self.names
            .iter()
            .position(|entry| entry == &name)
            .and_then(|id| u32::try_from(id).ok())
    }

    #[must_use]
    pub fn name(&self, id: u32) -> Option<&str> {
        self.names.get(id as usize).map(String::as_str)
    }

    #[must_use]
    pub fn tags(&self) -> &BTreeMap<String, Vec<u16>> {
        &self.tags
    }

    #[must_use]
    pub fn patterns(&self, tag: &str) -> Vec<String> {
        self.tags
            .get(&normalize(tag.strip_prefix('#').unwrap_or(tag)))
            .into_iter()
            .flatten()
            .filter_map(|&id| self.name(u32::from(id)).map(str::to_owned))
            .collect()
    }

    #[must_use]
    pub fn is_loom_item(&self, id: u16) -> bool {
        self.loom_items.contains(&id)
    }
}

fn normalize(name: &str) -> String {
    if name.contains(':') {
        name.to_owned()
    } else {
        format!("minecraft:{name}")
    }
}

static ACTIVE: OnceLock<BannerRegistry> = OnceLock::new();
static VANILLA: LazyLock<BannerRegistry> = LazyLock::new(|| {
    use crate::tag::{RegistryKey, get_latest_map};
    let names = crate::registry::REGISTRY_V_26_3
        .iter()
        .find(|registry| registry.registry_id == "banner_pattern")
        .map_or_else(Vec::new, |registry| {
            registry
                .entries
                .iter()
                .map(|entry| entry.name.to_owned())
                .collect()
        });
    let tags = get_latest_map(RegistryKey::BannerPattern)
        .entries()
        .map(|(&name, value)| (name.to_owned(), value.1.to_vec()))
        .collect();
    let loom_items = crate::tag::Item::MINECRAFT_LOOM_PATTERNS.1.to_vec();
    BannerRegistry::new(names, tags, loom_items)
});

pub fn install(registry: BannerRegistry) -> bool {
    ACTIVE.set(registry).is_ok()
}

#[must_use]
pub fn active() -> &'static BannerRegistry {
    ACTIVE.get().unwrap_or(&VANILLA)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn namespaced_patterns_and_order_match_raw_ids() {
        let registry = BannerRegistry::new(
            vec!["base".into(), "custom:dragon".into(), "custom:lion".into()],
            BTreeMap::from([("custom:pattern".into(), vec![2, 1, 99])]),
            vec![100],
        );
        assert_eq!(registry.raw_id("minecraft:base"), Some(0));
        assert_eq!(registry.raw_id("custom:dragon"), Some(1));
        assert_eq!(registry.raw_id("dragon"), None);
        assert_eq!(
            registry.patterns("#custom:pattern"),
            ["custom:lion", "custom:dragon"]
        );
        assert!(registry.is_loom_item(100));
        assert!(!registry.is_loom_item(101));
    }
}
