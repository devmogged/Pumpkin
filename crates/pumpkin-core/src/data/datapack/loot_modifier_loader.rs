//! Ordered additive loot tables from NeoForge-compatible datapacks.
use std::{collections::HashMap, fs, path::Path, sync::Arc};

use pumpkin_util::{identifier::Identifier, loot_table::DynamicLootTable};
use serde::Deserialize;

use super::LoadedDatapack;
use crate::world::loot::LootTableHandle;

#[derive(Deserialize)]
struct ModifierList {
    #[serde(default)]
    replace: bool,
    entries: Vec<String>,
}

#[derive(Deserialize)]
struct Modifier {
    #[serde(rename = "type")]
    kind: String,
    conditions: Vec<Condition>,
    table: String,
}

#[derive(Deserialize)]
struct Condition {
    condition: String,
    loot_table_id: String,
}

/// The supported modifier subset is deliberately strict: a single loot table
/// identity condition and an additive table. Unsupported conditions must never
/// be treated as unconditional drops.
pub(super) fn load(packs: &[LoadedDatapack]) -> HashMap<String, Vec<String>> {
    let mut entries = Vec::new();
    for pack in packs {
        let path = pack
            .root_path
            .join("data/neoforge/loot_modifiers/global_loot_modifiers.json");
        let Ok(json) = fs::read_to_string(&path) else {
            continue;
        };
        let Ok(list) = serde_json::from_str::<ModifierList>(&json) else {
            tracing::warn!("Invalid loot modifier list {}", path.display());
            continue;
        };
        if list.replace {
            entries.clear();
        }
        for entry in list.entries {
            if let Some(entry) = normalized(&entry) {
                entries.retain(|old| old != &entry);
                entries.push(entry);
            } else {
                tracing::warn!("Invalid loot modifier id {entry}");
            }
        }
    }

    let mut additions = HashMap::<String, Vec<String>>::new();
    for entry in entries {
        let Some((namespace, path)) = safe_id(&entry) else {
            tracing::warn!("Invalid loot modifier id {entry}");
            continue;
        };
        // Later enabled packs override the modifier definition itself.
        let file = packs.iter().rev().find_map(|pack| {
            let file = pack
                .root_path
                .join("data")
                .join(namespace)
                .join("loot_modifiers")
                .join(format!("{path}.json"));
            file.is_file().then_some(file)
        });
        let modifier = file
            .and_then(|file| fs::read_to_string(file).ok())
            .and_then(|json| serde_json::from_str::<Modifier>(&json).ok());
        let Some(modifier) = modifier else {
            tracing::warn!("Missing or unsupported loot modifier {entry}");
            continue;
        };
        let [condition] = modifier.conditions.as_slice() else {
            tracing::warn!("Unsupported loot modifier conditions for {entry}");
            continue;
        };
        if modifier.kind != "neoforge:add_table" || condition.condition != "neoforge:loot_table_id"
        {
            tracing::warn!("Unsupported loot modifier {entry}");
            continue;
        }
        let (Some(target), Some(table)) = (
            normalized(&condition.loot_table_id),
            normalized(&modifier.table),
        ) else {
            tracing::warn!("Invalid loot table reference in modifier {entry}");
            continue;
        };
        additions.entry(target).or_default().push(table);
    }
    additions
}

fn safe_id(value: &str) -> Option<(&str, &str)> {
    let id = Identifier::parse(value).ok()?;
    // Identifier owns its strings, so validate the original slices too.
    let (namespace, path) = value.split_once(':').unwrap_or(("minecraft", value));
    if id.namespace() != namespace
        || id.path() != path
        || !Path::new(namespace)
            .components()
            .chain(Path::new(path).components())
            .all(|part| matches!(part, std::path::Component::Normal(_)))
        || namespace.is_empty()
        || path.is_empty()
    {
        return None;
    }
    Some((namespace, path))
}

fn normalized(value: &str) -> Option<String> {
    let (namespace, path) = safe_id(value)?;
    Some(format!("{namespace}:{path}"))
}

#[derive(Default)]
pub(super) struct LootRegistry {
    pub tables: HashMap<String, Arc<DynamicLootTable>>,
    pub additions: HashMap<String, Vec<String>>,
}

impl LootRegistry {
    fn raw(&self, key: &str) -> Option<LootTableHandle> {
        self.tables
            .get(key)
            .cloned()
            .map(LootTableHandle::Dynamic)
            .or_else(|| pumpkin_data::loot_table::get_loot_table(key).map(LootTableHandle::Static))
    }

    pub fn get(&self, key: &str) -> Option<LootTableHandle> {
        let full_key = if key.contains(':') {
            key.to_owned()
        } else {
            format!("minecraft:{key}")
        };
        let base = self
            .raw(&full_key)
            .or_else(|| self.raw(key))?
            .named(full_key.clone());
        let additions = self
            .additions
            .get(&full_key)
            .into_iter()
            .flatten()
            .filter_map(|table| self.raw(table).map(|handle| handle.named(table.clone())))
            .collect::<Vec<_>>();
        Some(base.with_additions(additions))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::datapack::loot_table_loader::parse_loot_table;
    use crate::world::loot::LootContextParameters;
    use pumpkin_data::{Enchantment, item::Item, item_stack::ItemStack};

    fn pack(path: &Path, entries: &[&str], replace: bool) -> LoadedDatapack {
        let dir = path.join("data/neoforge/loot_modifiers");
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("global_loot_modifiers.json"),
            serde_json::json!({"replace": replace, "entries": entries}).to_string(),
        )
        .unwrap();
        LoadedDatapack {
            id: path.display().to_string(),
            name: String::new(),
            description: String::new(),
            pack_format: 0,
            root_path: path.to_owned(),
            recipe_count: 0,
            function_count: 0,
            known_packs: Vec::new(),
        }
    }

    fn modifier(pack: &LoadedDatapack, id: &str, table: &str) {
        let dir = pack.root_path.join("data/test/loot_modifiers");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(format!("{id}.json")), serde_json::json!({
            "type": "neoforge:add_table",
            "conditions": [{"condition": "neoforge:loot_table_id", "loot_table_id": "minecraft:blocks/glass"}],
            "table": table
        }).to_string()).unwrap();
    }

    #[test]
    fn lists_compose_override_and_replace_in_pack_order() {
        let tmp = tempfile::tempdir().unwrap();
        let a = pack(&tmp.path().join("a"), &["test:a", "test:b"], false);
        modifier(&a, "a", "test:old");
        modifier(&a, "b", "test:b");
        let b = pack(&tmp.path().join("b"), &["test:a", "test:c"], false);
        modifier(&b, "a", "test:new");
        modifier(&b, "c", "test:c");
        assert_eq!(
            load(&[a.clone(), b.clone()])["minecraft:blocks/glass"],
            ["test:b", "test:new", "test:c"]
        );
        let c = pack(&tmp.path().join("c"), &["test:c"], true);
        assert_eq!(load(&[a, b, c])["minecraft:blocks/glass"], ["test:c"]);
        assert!(load(&[]).is_empty());
        assert!(safe_id("test:../../outside").is_none());
    }

    #[test]
    fn additions_keep_base_and_use_original_tool_context() {
        let mut registry = LootRegistry::default();
        let table = parse_loot_table(r#"{
            "type": "minecraft:block",
            "pools": [{"rolls": 1, "entries": [{"type":"minecraft:item", "name":"minecraft:stick"}]}]
        }"#).unwrap();
        registry.tables.insert("test:bonus".into(), Arc::new(table));
        registry
            .additions
            .insert("minecraft:blocks/glass".into(), vec!["test:bonus".into()]);
        let handle = registry.get("minecraft:blocks/glass").unwrap();
        let normal = handle.generate_loot(42);
        assert!(normal.iter().any(|stack| stack.item == &Item::STICK));
        assert!(!normal.iter().any(|stack| stack.item == &Item::GLASS));
        let mut tool = ItemStack::new(1, &Item::DIAMOND_PICKAXE);
        tool.add_enchantment(&Enchantment::SILK_TOUCH, 1);
        let params = LootContextParameters {
            tool: Some(tool),
            ..Default::default()
        };
        let silk = handle.generate_loot_with_context(42, &params);
        assert!(silk.iter().any(|stack| stack.item == &Item::STICK));
        assert!(silk.iter().any(|stack| stack.item == &Item::GLASS));
    }

    #[test]
    fn additive_table_uses_explosion_radius_after_count_limit() {
        let mut registry = LootRegistry::default();
        let table = parse_loot_table(
            r#"{
            "type":"minecraft:block",
            "pools":[{"rolls":1,"entries":[{"type":"minecraft:item","name":"minecraft:stick"}],
                "functions":[{"function":"minecraft:set_count","count":32},
                {"function":"minecraft:limit_count","limit":{"max":4}},
                {"function":"minecraft:explosion_decay"}]}]
        }"#,
        )
        .unwrap();
        registry.tables.insert("test:bonus".into(), Arc::new(table));
        registry
            .additions
            .insert("minecraft:blocks/glass".into(), vec!["test:bonus".into()]);
        let handle = registry.get("minecraft:blocks/glass").unwrap();
        let count = |seed, params: &LootContextParameters<'_>| {
            handle
                .generate_loot_with_context(seed, params)
                .iter()
                .filter(|stack| stack.item == &Item::STICK)
                .map(|stack| i32::from(stack.item_count))
                .sum::<i32>()
        };
        let normal = LootContextParameters::default();
        let explosion = LootContextParameters {
            explosion_radius: Some(4.0),
            ..Default::default()
        };
        let mut reduced = false;
        for seed in 0..64 {
            assert_eq!(count(seed, &normal), 4);
            let survived = count(seed, &explosion);
            assert!((0..=4).contains(&survived));
            reduced |= survived < 4;
        }
        assert!(
            reduced,
            "additive table must not lose the explosion context"
        );
    }
}
