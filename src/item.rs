use serde::{Deserialize, Serialize};

use crate::mob::DamageType;
use crate::skill::Skill;

#[derive(Debug, Copy, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub enum EquipLocation {
    Head,
    Chest,
    Gloves,
    Legs,
    Feet,
    Neck,
    Finger,
    Weapon,
    Weapon2h,
    Bag,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Rarity {
    #[default]
    Common,
    Uncommon,
    Rare,
    Legendary,
    Never, // shop or quest only; never drops
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ItemCategory {
    /// Used up: potions, bandages, scrolls.
    Consumable,
    /// One- or two-handed weapons.
    Weapon,
    /// Head, chest, gloves, legs and feet.
    Armor,
    /// Neck and finger slots.
    Accessory,
    Bag,
    /// Not equippable and not usable: keys, gems, quest items.
    Misc,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Effect {
    Damage { amount: u32, damage_type: DamageType }, // Cause damage to a mob
    Heal { amount: u32 }, // Increase hits to self
    Defend {
        amount: i32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        damage_type: Option<DamageType> }, // Damage reduction for a specific type, None is all types
    Skill { amount: i32, skill: Skill }, // Add to skill
    Capacity { slots: u32 },
    Custom { name: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Item {
    pub id: String,
    pub name: String,
    pub codex: String,
    pub level: u32,
    pub value: u32,
    #[serde(default)]
    pub rarity: Rarity,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub equip_to: Option<EquipLocation>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attack_rate: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uses: Option<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub effects: Vec<Effect>,
    #[serde(default)]
    pub stackable: bool,
}

impl Item {
    /// This item's category, based on where it equips and whether it has uses.
    pub fn category(&self) -> ItemCategory {
        match self.equip_to {
            Some(EquipLocation::Weapon | EquipLocation::Weapon2h) => ItemCategory::Weapon,
            Some(
                EquipLocation::Head
                | EquipLocation::Chest
                | EquipLocation::Gloves
                | EquipLocation::Legs
                | EquipLocation::Feet,
            ) => ItemCategory::Armor,
            Some(EquipLocation::Neck | EquipLocation::Finger) => ItemCategory::Accessory,
            Some(EquipLocation::Bag) => ItemCategory::Bag,
            None if self.uses.is_some() => ItemCategory::Consumable,
            None => ItemCategory::Misc,
        }
    }

    /// Whether loot tables may pick this item.
    pub fn can_drop(&self) -> bool {
        self.rarity != Rarity::Never
    }
}