mod effect;
mod treasure;

pub use effect::Effect;
pub use treasure::{eligible_items, level_range, Loot, Reward, TreasureTable};

use serde::{Deserialize, Serialize};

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
    /// Off hand only. Never deals damage.
    Shield,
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
    /// Head, chest, gloves, legs, feet and shields.
    Armor,
    /// Neck and finger slots.
    Accessory,
    Bag,
    /// Not equippable and not usable: keys, gems, quest items.
    Misc,
}

impl ItemCategory {
    pub fn name(self) -> &'static str {
        match self {
            ItemCategory::Consumable => "Consumable",
            ItemCategory::Weapon => "Weapon",
            ItemCategory::Armor => "Armor",
            ItemCategory::Accessory => "Accessory",
            ItemCategory::Bag => "Bag",
            ItemCategory::Misc => "Misc",
        }
    }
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
    /// Free-form labels such as "Dagger", "Blade" or "Heavy Armor", for abilities
    /// and other rules to check. The game also adds a few automatically (see
    /// `Item::auto_tags`), so those never need writing here.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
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
                | EquipLocation::Feet
                | EquipLocation::Shield,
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

    /// Tags worked out from the item's other fields: its category ("Weapon",
    /// "Armor"...), "One-Handed" or "Two-Handed" for weapons, and "Shield".
    pub fn auto_tags(&self) -> Vec<&'static str> {
        let mut tags = vec![self.category().name()];
        match self.equip_to {
            Some(EquipLocation::Weapon) => tags.push("One-Handed"),
            Some(EquipLocation::Weapon2h) => tags.push("Two-Handed"),
            Some(EquipLocation::Shield) => tags.push("Shield"),
            _ => {}
        }
        tags
    }

    /// Every tag: the automatic ones first, then those from the data file.
    pub fn all_tags(&self) -> Vec<&str> {
        let mut tags = self.auto_tags();
        tags.extend(self.tags.iter().map(String::as_str));
        tags
    }

    /// Whether the item has this tag. Ignores case, so "dagger" matches "Dagger".
    pub fn has_tag(&self, tag: &str) -> bool {
        self.all_tags().iter().any(|t| t.eq_ignore_ascii_case(tag))
    }

    /// Checks the hand-written tags: none blank, none repeated, and none that
    /// the game already adds automatically.
    pub fn validate(&self) -> Result<(), String> {
        let auto = self.auto_tags();
        for (i, tag) in self.tags.iter().enumerate() {
            if tag.trim().is_empty() {
                return Err(format!("'{}' has a blank tag", self.id));
            }
            if self.tags[..i].iter().any(|t| t.eq_ignore_ascii_case(tag)) {
                return Err(format!("'{}' lists the tag '{tag}' twice", self.id));
            }
            if auto.iter().any(|t| t.eq_ignore_ascii_case(tag)) {
                return Err(format!("'{}': the tag '{tag}' is added automatically; remove it", self.id));
            }
        }
        Ok(())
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
        for i in &v {
            assert!(ids.insert(i.id.clone()), "dup {}", i.id);
            i.validate().unwrap();
        }
        println!("loaded {}", v.len());
    }

    #[test]
    fn tags() {
        let item: Item = serde_json::from_str(
            r#"{"id":"d","name":"Dagger","codex":"","level":1,"value":1,
                "equip_to":"Weapon","tags":["Dagger","Blade"]}"#,
        )
        .unwrap();
        assert_eq!(item.all_tags(), ["Weapon", "One-Handed", "Dagger", "Blade"]);
        assert!(item.has_tag("dagger"));
        assert!(item.has_tag("Weapon"));
        assert!(!item.has_tag("Two-Handed"));

        let mut bad = item.clone();
        bad.tags.push("weapon".into());
        assert!(bad.validate().is_err());
        bad.tags = vec!["Blade".into(), "blade".into()];
        assert!(bad.validate().is_err());
    }
}