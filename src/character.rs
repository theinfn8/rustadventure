use serde::{Deserialize, Serialize};
use std::collections::HashMap;

use crate::combat::Damage;
use crate::inventory::{Inventory, InventoryItem};
use crate::item::{Effect, EquipLocation};
use crate::mob::DamageType;
use crate::skill::Skills;

pub const BASE_INVENTORY_SLOTS: u32 = 4;

/// Damage of a basic attack with no weapon in the main hand.
pub const UNARMED_DAMAGE: u32 = 1;

/// Ticks (~0.1 s each) to recover after a basic attack, when the weapon doesn't set its own.
pub const UNARMED_ATTACK_RATE: u32 = 15;
pub const ONE_HANDED_ATTACK_RATE: u32 = 20;
pub const TWO_HANDED_ATTACK_RATE: u32 = 30;

/// Where an item to equip is taken from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Bag,
    Bank,
}

/// Why an equip attempt was refused. Nothing is moved when this is returned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EquipError {
    /// No entry at that index.
    NoSuchItem,
    /// The item has no equip_to location.
    NotEquippable,
    /// A slot was requested that this item can't go in.
    WrongSlot,
}

/// What an equip or unequip moved, so the caller can write messages.
#[derive(Debug, Default)]
pub struct GearChange {
    /// Items taken off (replaced or unequipped), now in the bank.
    pub removed: Vec<InventoryItem>,
    /// Items moved from the bag to the bank because the bag got smaller.
    pub overflow: Vec<InventoryItem>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Slot {
    Head,
    Chest,
    Gloves,
    Legs,
    Feet,
    Neck,
    Finger1,
    Finger2,
    MainHand,
    OffHand,
    Bag,
}

impl Slot {
    pub fn for_location(loc: EquipLocation) -> &'static [Slot] {
        match loc {
            EquipLocation::Head => &[Slot::Head],
            EquipLocation::Chest => &[Slot::Chest],
            EquipLocation::Gloves => &[Slot::Gloves],
            EquipLocation::Legs => &[Slot::Legs],
            EquipLocation::Feet => &[Slot::Feet],
            EquipLocation::Neck => &[Slot::Neck],
            EquipLocation::Finger => &[Slot::Finger1, Slot::Finger2],
            EquipLocation::Weapon => &[Slot::MainHand, Slot::OffHand],
            EquipLocation::Weapon2h => &[Slot::MainHand],
            EquipLocation::Bag => &[Slot::Bag],
        }
    }

    /// Name for menus and messages.
    pub fn name(self) -> &'static str {
        match self {
            Slot::Head => "Head",
            Slot::Chest => "Chest",
            Slot::Gloves => "Gloves",
            Slot::Legs => "Legs",
            Slot::Feet => "Feet",
            Slot::Neck => "Neck",
            Slot::Finger1 => "Ring 1",
            Slot::Finger2 => "Ring 2",
            Slot::MainHand => "Main hand",
            Slot::OffHand => "Off hand",
            Slot::Bag => "Bag",
        }
    }

    pub const ALL: [Slot; 11] = [
        Slot::Head,
        Slot::Neck,
        Slot::Chest,
        Slot::Gloves,
        Slot::Finger1,
        Slot::Finger2,
        Slot::Legs,
        Slot::Feet,
        Slot::MainHand,
        Slot::OffHand,
        Slot::Bag,
    ];
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Equipment {
    pub head: Option<InventoryItem>,
    pub chest: Option<InventoryItem>,
    pub gloves: Option<InventoryItem>,
    pub legs: Option<InventoryItem>,
    pub feet: Option<InventoryItem>,
    pub neck: Option<InventoryItem>,
    pub finger1: Option<InventoryItem>,
    pub finger2: Option<InventoryItem>,
    pub main_hand: Option<InventoryItem>,
    pub off_hand: Option<InventoryItem>,
    pub bag: Option<InventoryItem>,
}

impl Equipment {
    pub fn get_mut(&mut self, slot: Slot) -> &mut Option<InventoryItem> {
        match slot {
            Slot::Head => &mut self.head,
            Slot::Chest => &mut self.chest,
            Slot::Gloves => &mut self.gloves,
            Slot::Legs => &mut self.legs,
            Slot::Feet => &mut self.feet,
            Slot::Neck => &mut self.neck,
            Slot::Finger1 => &mut self.finger1,
            Slot::Finger2 => &mut self.finger2,
            Slot::MainHand => &mut self.main_hand,
            Slot::OffHand => &mut self.off_hand,
            Slot::Bag => &mut self.bag,
        }
    }

    pub fn get(&self, slot: Slot) -> &Option<InventoryItem> {
        match slot {
            Slot::Head => &self.head,
            Slot::Chest => &self.chest,
            Slot::Gloves => &self.gloves,
            Slot::Legs => &self.legs,
            Slot::Feet => &self.feet,
            Slot::Neck => &self.neck,
            Slot::Finger1 => &self.finger1,
            Slot::Finger2 => &self.finger2,
            Slot::MainHand => &self.main_hand,
            Slot::OffHand => &self.off_hand,
            Slot::Bag => &self.bag,
        }
    }

    /// Everything currently equipped, in Slot::ALL order.
    pub fn iter(&self) -> impl Iterator<Item = &InventoryItem> {
        Slot::ALL.into_iter().filter_map(|slot| self.get(slot).as_ref())
    }

    /// Every effect from every equipped item.
    pub fn effects(&self) -> impl Iterator<Item = &'static Effect> + '_ {
        self.iter().flat_map(|entry| entry.template().effects.iter())
    }

    /// True when the main hand holds a two-handed weapon.
    pub fn off_hand_blocked(&self) -> bool {
        self.main_hand
            .as_ref()
            .is_some_and(|e| e.template().equip_to == Some(EquipLocation::Weapon2h))
    }
}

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
        }
    }

    // ---- Equipping (only offered at the bank) ----

    /// Equip the item at `index` in the bag or bank.
    ///
    /// `slot` picks a specific slot (e.g. which ring finger). With `None`, the first empty
    /// slot the item fits is used, or the first one is replaced if all are full.
    /// Anything taken off goes to the bank. If the bag size changes, items that no longer
    /// fit move to the bank as well.
    pub fn equip(&mut self, from: Source, index: usize, slot: Option<Slot>) -> Result<GearChange, EquipError> {
        // Look first, so nothing moves if the request is invalid.
        let entry = match from {
            Source::Bag => self.inventory.get(index),
            Source::Bank => self.bank.get(index),
        }
        .ok_or(EquipError::NoSuchItem)?;
        let location = entry.template().equip_to.ok_or(EquipError::NotEquippable)?;
        let target = self.choose_slot(location, slot)?;

        // Take one copy out of the source.
        let item = match from {
            Source::Bag => self.inventory.remove(index, 1),
            Source::Bank => self.bank.remove(index, 1),
        }
        .ok_or(EquipError::NoSuchItem)?;

        // Clear whatever the new item displaces.
        let mut change = GearChange::default();
        let clear: &[Slot] = if location == EquipLocation::Weapon2h {
            &[Slot::MainHand, Slot::OffHand] // two-handed: empty both hands
        } else if target == Slot::OffHand && self.gear.off_hand_blocked() {
            &[Slot::MainHand] // off hand blocked by a two-handed weapon: remove it
        } else {
            std::slice::from_ref(&target)
        };
        for &s in clear {
            if let Some(old) = self.gear.get_mut(s).take() {
                change.removed.push(old);
            }
        }

        *self.gear.get_mut(target) = Some(item);

        self.store_in_bank(&change.removed);
        change.overflow = self.resize_bag();
        Ok(change)
    }

    /// Take off whatever is in `slot` and put it in the bank.
    /// Returns None if the slot was already empty.
    pub fn unequip(&mut self, slot: Slot) -> Option<GearChange> {
        let old = self.gear.get_mut(slot).take()?;
        let mut change = GearChange { removed: vec![old], overflow: Vec::new() };
        self.store_in_bank(&change.removed);
        change.overflow = self.resize_bag();
        Some(change)
    }

    /// Pick the slot for an item with this equip location.
    fn choose_slot(&self, location: EquipLocation, requested: Option<Slot>) -> Result<Slot, EquipError> {
        let candidates = Slot::for_location(location);
        if let Some(slot) = requested {
            return if candidates.contains(&slot) { Ok(slot) } else { Err(EquipError::WrongSlot) };
        }
        let empty = candidates.iter().copied().find(|&s| {
            self.gear.get(s).is_none() && !(s == Slot::OffHand && self.gear.off_hand_blocked())
        });
        Ok(empty.unwrap_or(candidates[0]))
    }

    fn store_in_bank(&mut self, items: &[InventoryItem]) {
        for item in items {
            // The bank is unlimited, so this can't fail.
            self.bank.add(item.clone()).expect("bank is full");
        }
    }

    /// Apply the current bag size; anything that no longer fits goes to the bank.
    fn resize_bag(&mut self) -> Vec<InventoryItem> {
        let overflow = self.inventory.set_max_slots(Some(self.inventory_slots()));
        self.store_in_bank(&overflow);
        overflow
    }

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

    // ---- Totals from gear ----

    /// Base skills plus every Skill effect on equipped gear. Use this to fill a run's pools.
    pub fn total_skills(&self) -> Skills {
        let mut total = self.skills;
        for effect in self.gear.effects() {
            if let Effect::Skill { amount, skill } = effect {
                *total.get_mut(*skill) += amount;
            }
        }
        total
    }

    /// The components of a basic attack: one per Damage effect on the main-hand weapon.
    /// With no weapon (or a weapon with no Damage effects), a single unarmed Physical hit.
    pub fn attack_damage(&self) -> Vec<Damage> {
        let from_weapon: Vec<Damage> = self
            .gear
            .main_hand
            .iter()
            .flat_map(|weapon| weapon.template().effects.iter())
            .filter_map(|effect| match effect {
                Effect::Damage { amount, damage_type } => Some(Damage::new(*amount, *damage_type)),
                _ => None,
            })
            .collect();
        if from_weapon.is_empty() {
            vec![Damage::new(UNARMED_DAMAGE, DamageType::Physical)]
        } else {
            from_weapon
        }
    }

    /// Ticks to recover after a basic attack: the weapon's own attack_rate, or the
    /// default for its type. Lighter weapons recover faster.
    pub fn attack_rate(&self) -> u32 {
        let Some(weapon) = &self.gear.main_hand else {
            return UNARMED_ATTACK_RATE;
        };
        let item = weapon.template();
        item.attack_rate.unwrap_or(match item.equip_to {
            Some(EquipLocation::Weapon2h) => TWO_HANDED_ATTACK_RATE,
            _ => ONE_HANDED_ATTACK_RATE,
        })
    }

    /// Damage reduction against one damage type, from all equipped gear.
    /// A Defend with no damage type counts against every type. Never below 0.
    pub fn defense_against(&self, damage_type: DamageType) -> u32 {
        let total: i32 = self
            .gear
            .effects()
            .filter_map(|effect| match effect {
                Effect::Defend { amount, damage_type: dt } if dt.is_none_or(|t| t == damage_type) => {
                    Some(*amount)
                }
                _ => None,
            })
            .sum();
        total.max(0) as u32
    }

    /// Damage after armor, e.g. for an incoming mob attack.
    pub fn damage_after_defense(&self, amount: u32, damage_type: DamageType) -> u32 {
        amount.saturating_sub(self.defense_against(damage_type))
    }

    /// Bag capacity: the base slots plus any Capacity effect on the equipped bag.
    pub fn inventory_slots(&self) -> u32 {
        let from_bag: u32 = self
            .gear
            .bag
            .iter()
            .flat_map(|entry| entry.template().effects.iter())
            .filter_map(|effect| match effect {
                Effect::Capacity { slots } => Some(*slots),
                _ => None,
            })
            .sum();
        BASE_INVENTORY_SLOTS + from_bag
    }
}