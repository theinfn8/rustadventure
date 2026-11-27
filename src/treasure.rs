use std::collections::HashMap;

use rand::seq::IndexedRandom;
use rand::Rng;
use serde::{Deserialize, Serialize};

use crate::data::{self, TownData};
use crate::item::{Item, ItemCategory, Rarity};

fn always() -> u32 {
    100
}

/// One possible reward in a treasure table. Each reward is rolled on its own, so a
/// single table can give gold and several items at once.
///
/// Amounts and item levels are relative to the level of whatever is being looted
/// (a mob's level, or the floor's level for a chest), so one table works on every floor.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Reward {
    /// Gold: base + level × (a random number from per_level_min to per_level_max).
    Gold {
        #[serde(default)]
        base: u32,
        per_level_min: u32,
        per_level_max: u32,
        /// Percent chance this reward drops at all (default 100).
        #[serde(default = "always")]
        chance: u32,
    },
    /// A random item whose level is within the offsets of the source's level.
    Item {
        level_offset_min: i32,
        level_offset_max: i32,
        /// Only items of these categories. Empty means any category.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        categories: Vec<ItemCategory>,
        #[serde(default = "always")]
        chance: u32,
    },
    /// One specific item, e.g. a boss's guaranteed drop.
    Fixed {
        item_id: String,
        #[serde(default = "always")]
        chance: u32,
    },
}

/// A treasure "kind": standard, generous, hoard... Mobs pick one with their treasure_code.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TreasureTable {
    pub code: u32,
    /// Optional label, for reading the JSON.
    #[serde(default)]
    pub name: String,
    /// Relative odds of each rarity tier when an Item reward picks an item.
    /// Tiers left out never drop from this table.
    pub rarity_odds: HashMap<Rarity, u32>,
    pub rewards: Vec<Reward>,
}

/// What actually dropped: the result of rolling a table.
#[derive(Debug, Clone, Copy)]
pub enum Loot {
    Gold(u32),
    Item(&'static Item),
}

impl TreasureTable {
    /// Roll every reward for a source of the given level, in `town`'s dungeon.
    pub fn roll(&'static self, town: &'static TownData, level: u32, rng: &mut impl Rng) -> Vec<Loot> {
        let mut loot = Vec::new();
        for reward in &self.rewards {
            match reward {
                Reward::Gold { base, per_level_min, per_level_max, chance } => {
                    if passes(*chance, rng) {
                        let per_level = rng.random_range(*per_level_min..=*per_level_max);
                        let amount = base + level.max(1) * per_level;
                        if amount > 0 {
                            loot.push(Loot::Gold(amount));
                        }
                    }
                }
                Reward::Item { level_offset_min, level_offset_max, categories, chance } => {
                    if passes(*chance, rng) {
                        let levels = level_range(level, *level_offset_min, *level_offset_max);
                        if let Some(item) = self.pick_item(town, levels, categories, rng) {
                            loot.push(Loot::Item(item));
                        }
                    }
                }
                Reward::Fixed { item_id, chance } => {
                    if passes(*chance, rng) {
                        if let Some(item) = data::item(item_id) {
                            loot.push(Loot::Item(item));
                        }
                    }
                }
            }
        }
        loot
    }

    /// Two-step pick: choose a rarity tier (only among tiers with eligible items),
    /// then an item from that tier with equal chance.
    fn pick_item(
        &self,
        town: &'static TownData,
        levels: (u32, u32),
        categories: &[ItemCategory],
        rng: &mut impl Rng,
    ) -> Option<&'static Item> {
        let eligible = eligible_items(town, levels, categories);

        let tiers: Vec<(Rarity, u32)> = self
            .rarity_odds
            .iter()
            .filter(|(rarity, weight)| **weight > 0 && eligible.iter().any(|i| i.rarity == **rarity))
            .map(|(rarity, weight)| (*rarity, *weight))
            .collect();
        let (tier, _) = tiers.choose_weighted(rng, |(_, weight)| *weight).ok()?;

        let in_tier: Vec<&'static Item> =
            eligible.into_iter().filter(|i| i.rarity == *tier).collect();
        in_tier.choose(rng).copied()
    }
}

/// Every droppable item in `town`'s drop pool within the level range and categories.
pub fn eligible_items(
    town: &'static TownData,
    levels: (u32, u32),
    categories: &[ItemCategory],
) -> Vec<&'static Item> {
    let (min, max) = levels;
    town.drop_pool()
        .filter(|i| i.can_drop())
        .filter(|i| (min..=max).contains(&i.level))
        .filter(|i| categories.is_empty() || categories.contains(&i.category()))
        .collect()
}

/// The item level range for a source level and a reward's offsets, never below level 1.
pub fn level_range(level: u32, offset_min: i32, offset_max: i32) -> (u32, u32) {
    let shift = |offset: i32| (level as i32 + offset).max(1) as u32;
    (shift(offset_min), shift(offset_max))
}

fn passes(chance: u32, rng: &mut impl Rng) -> bool {
    chance >= 100 || rng.random_range(0..100) < chance
}