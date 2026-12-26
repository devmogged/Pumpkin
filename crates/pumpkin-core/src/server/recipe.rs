use std::sync::{
    RwLock,
    atomic::{AtomicBool, Ordering},
};

use pumpkin_inventory::crafting::recipe_provider::RecipeProvider;
pub use pumpkin_protocol::codec::recipe::DynamicRecipe;

pub struct RecipeManager {
    dynamic_recipes: RwLock<Vec<DynamicRecipe>>,
    has_dynamic_brewing: AtomicBool,
}

impl Default for RecipeManager {
    fn default() -> Self {
        Self::new()
    }
}

impl RecipeManager {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            dynamic_recipes: RwLock::new(Vec::new()),
            has_dynamic_brewing: AtomicBool::new(false),
        }
    }

    pub fn add_recipe(&self, recipe: DynamicRecipe) {
        let is_brewing = matches!(recipe, DynamicRecipe::Brewing(_));
        let mut recipes = self
            .dynamic_recipes
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        recipes.push(recipe);
        if is_brewing {
            self.has_dynamic_brewing.store(true, Ordering::Release);
        }
    }

    pub fn add_recipes(&self, new_recipes: impl IntoIterator<Item = DynamicRecipe>) {
        let mut recipes = self
            .dynamic_recipes
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let start = recipes.len();
        recipes.extend(new_recipes);
        if recipes[start..]
            .iter()
            .any(|recipe| matches!(recipe, DynamicRecipe::Brewing(_)))
        {
            self.has_dynamic_brewing.store(true, Ordering::Release);
        }
    }

    pub fn set_recipes(&self, new_recipes: Vec<DynamicRecipe>) {
        let has_brewing = new_recipes
            .iter()
            .any(|recipe| matches!(recipe, DynamicRecipe::Brewing(_)));
        let mut recipes = self
            .dynamic_recipes
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *recipes = new_recipes;
        self.has_dynamic_brewing
            .store(has_brewing, Ordering::Release);
    }

    pub fn clear(&self) {
        let mut recipes = self
            .dynamic_recipes
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        recipes.clear();
        self.has_dynamic_brewing.store(false, Ordering::Release);
    }

    #[must_use]
    pub fn has_dynamic_brewing_recipes(&self) -> bool {
        self.has_dynamic_brewing.load(Ordering::Acquire)
    }

    pub fn with_dynamic_recipes<R>(&self, f: impl FnOnce(&[DynamicRecipe]) -> R) -> R {
        let recipes = self
            .dynamic_recipes
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        f(&recipes)
    }

    pub fn get_dynamic_recipes_internal(&self) -> Vec<DynamicRecipe> {
        self.dynamic_recipes
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }
}

impl RecipeProvider for RecipeManager {
    fn get_dynamic_recipes(&self) -> Vec<DynamicRecipe> {
        self.dynamic_recipes
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }
}
