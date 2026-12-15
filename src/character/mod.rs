//! The player character: stats, gold, hits and dungeon progress. Gear lives in
//! `equipment`, the bag and bank in `inventory`, and skills in `skill`.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

mod equipment;
mod inventory;
mod learned;
mod leveling;
mod skill;

pub use equipment::{Equipment, GearChange, Slot, Source};
pub use inventory::{Inventory, InventoryItem};
pub use leveling::{level_cost, xp_for_kill, LevelReward};
pub use learned::{rank_cap_for_level, LearnedAbility, SlotRow, SLOT_COUNT};
pub use skill::{Skill, Skills};

pub const BASE_INVENTORY_SLOTS: u32 = 4;

/// Damage of a basic attack with no weapon in the main hand.
pub const UNARMED_DAMAGE: u32 = 1;

/// Ticks (~0.1 s each) to recover after a basic attack, when the weapon doesn't set its own.
pub const UNARMED_ATTACK_RATE: u32 = 15;
pub const ONE_HANDED_ATTACK_RATE: u32 = 20;
pub const TWO_HANDED_ATTACK_RATE: u32 = 30;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Character {
    pub name: String,
    pub level: u32,
    pub xp: u32,
    pub max_hits: u32,
    pub current_hits: u32,
    pub skills: Skills,
    pub gold: u32,
    pub bank_gold: u32,
    pub gear: Equipment,
    pub inventory: Inventory,
    pub bank: Inventory,
    /// Deepest floor unlocked in each town's dungeon (town id → floor).
    /// A dungeon that isn't listed hasn't been visited yet.
    #[serde(default)]
    pub dungeon_progress: HashMap<String, u32>,
    /// Discipline ids the character owns.
    #[serde(default)]
    pub disciplines: Vec<String>,
    /// Abilities learned from those disciplines, with rank and uses.
    #[serde(default)]
    pub abilities: Vec<LearnedAbility>,
    /// Ability ids in the action slots (keys 1-4).
    #[serde(default)]
    pub action_slots: [Option<String>; SLOT_COUNT],
    /// Ability ids in the ward slots (keys 5-8).
    #[serde(default)]
    pub ward_slots: [Option<String>; SLOT_COUNT],
}

impl Character {
    pub fn new(name: &str) -> Self {
        Self {
            name: name.to_string(),
            level: 1,
            xp: 0,
            max_hits: 20,
            current_hits: 20,
            skills: Skills { combat: 2, defense: 2, arcana: 2, thievery: 2 },
            gold: 25,
            bank_gold: 0,
            gear: Equipment::default(),
            inventory: Inventory::with_slots(BASE_INVENTORY_SLOTS),
            bank: Inventory::unlimited(),
            dungeon_progress: HashMap::new(),
            disciplines: Vec::new(),
            abilities: Vec::new(),
            action_slots: Default::default(),
            ward_slots: Default::default(),
        }
    }

    // ---- Gold ----

    pub fn deposit_gold(&mut self, amount: u32) -> u32 {
        let moved = amount.min(self.gold);
        self.gold -= moved;
        self.bank_gold += moved;
        moved
    }

    pub fn withdraw_gold(&mut self, amount: u32) -> u32 {
        let moved = amount.min(self.bank_gold);
        self.bank_gold -= moved;
        self.gold += moved;
        moved
    }

    // ---- Dungeon progress ----

    /// Deepest floor the character can start from in a town's dungeon.
    pub fn deepest_floor(&self, town_id: &str, first_floor: u32) -> u32 {
        self.dungeon_progress.get(town_id).copied().unwrap_or(first_floor).max(first_floor)
    }

    /// Record that `floor` is now reachable in a town's dungeon.
    pub fn unlock_floor(&mut self, town_id: &str, floor: u32) {
        let deepest = self.dungeon_progress.entry(town_id.to_string()).or_insert(floor);
        *deepest = (*deepest).max(floor);
    }

    // ---- Hits ----

    pub fn is_dead(&self) -> bool {
        self.current_hits == 0
    }

    /// Reduce hits, never below 0.
    pub fn take_damage(&mut self, amount: u32) {
        self.current_hits = self.current_hits.saturating_sub(amount);
    }

    /// Restore hits, never above max.
    pub fn heal(&mut self, amount: u32) {
        self.current_hits = (self.current_hits + amount).min(self.max_hits);
    }
}