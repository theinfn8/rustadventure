use serde::{Deserialize, Serialize};

use crate::mob::DamageType;
use crate::combat::Status;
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

/// What kind of item this is, for loot tables. Worked out from the item's other
/// fields (see `Item::category`), so it's never written in items.json.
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
    Heal { amount: u32 },                            // Increase hits to self
    Defend {
        amount: i32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        damage_type: Option<DamageType>, // None = all damage types
    }, // Damage reduction
    Skill { amount: i32, skill: Skill }, // Add to skill
    Capacity { slots: u32 },             // Extra inventory slots (bags)
    /// Remove a status, or every status if none is named.
    Cure {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        status: Option<Status>,
    },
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
    #[serde(default)]
    pub stackable: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub equip_to: Option<EquipLocation>,
    /// Weapons only: ticks to recover after an attack. If left out, a default
    /// for one- or two-handed weapons is used.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attack_rate: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uses: Option<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub effects: Vec<Effect>,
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

    /// What the item does, in a few words: "1 Physical dmg, +1 Combat".
    pub fn summary(&self) -> String {
        let parts: Vec<String> = self
            .effects
            .iter()
            .map(|effect| match effect {
                Effect::Damage { amount, damage_type } => format!("{amount} {damage_type} dmg"),
                Effect::Heal { amount } => format!("heals {amount}"),
                Effect::Defend { amount, damage_type: Some(t) } => format!("{amount:+} {t} armor"),
                Effect::Defend { amount, damage_type: None } => format!("{amount:+} armor"),
                Effect::Skill { amount, skill } => format!("{amount:+} {skill:?}"),
                Effect::Capacity { slots } => format!("+{slots} slots"),
                Effect::Cure { status: Some(s) } => format!("cures {}", s.name().to_lowercase()),
                Effect::Cure { status: None } => "cures all".to_string(),
                Effect::Custom { .. } => "special".to_string(),
            })
            .collect();
        parts.join(", ")
    }

    /// Whether loot tables may pick this item.
    pub fn can_drop(&self) -> bool {
        self.rarity != Rarity::Never
    }
}

#[cfg(test)]
mod t {
    use super::*;
    #[test]
    fn parse() {
        let v: Vec<Item> = serde_json::from_str(&std::fs::read_to_string("data/items.json").unwrap()).unwrap();
        let mut ids = std::collections::HashSet::new();
        for i in &v { assert!(ids.insert(i.id.clone()), "dup {}", i.id); }
        println!("loaded {}", v.len());
    }
}