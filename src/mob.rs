use rand::seq::IndexedRandom;
use rand::Rng;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

use crate::combat::{Affinity, Impact};
use std::fmt;

/// Elemental type of an attack. Matches the capitalized names in mobs.json
/// ("Physical", "Air", ...), so no rename attribute is needed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DamageType {
    Physical,
    Air,
    Earth,
    Water,
    Fire,
    Light,
    Dark,
}

impl fmt::Display for DamageType {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let s = match self {
            DamageType::Physical => "Physical",
            DamageType::Air => "Air",
            DamageType::Earth => "Earth",
            DamageType::Water => "Water",
            DamageType::Fire => "Fire",
            DamageType::Light => "Light",
            DamageType::Dark => "Dark",
        };
        write!(f, "{s}")
    }
}

/// One attack a mob can use. Attacks always hit for a fixed amount.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Attack {
    pub name: String,
    pub damage: u32,
    pub damage_type: DamageType,
    /// Message shown to the player when the attack timer reaches half of `rate`.
    pub prep_text: String,
    /// Attack timer length in game ticks (~0.1 s each).
    pub rate: u32,
    /// Anything the attack does besides its damage: poison, draining a skill...
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub effects: Vec<Impact>,
}

impl Attack {
    /// The tick (counting up from 0) at which `prep_text` should be shown.
    pub fn prep_tick(&self) -> u32 {
        self.rate / 2
    }

    /// The combat line, e.g. "Dungeon Rat attacks with Bite for 2".
    pub fn attack_text(&self, mob_name: &str) -> String {
        format!("{mob_name} attacks with {} for {}", self.name, self.damage)
    }
}

/// Read-only mob definition loaded from mobs.json.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Mob {
    pub id: String,
    pub name: String,
    /// Short description unlocked for the player, with a hint at its attacks.
    pub codex: String,
    pub level: u32,
    pub max_hits: u32,
    /// Index into the random treasure generator; higher means better rewards.
    pub treasure_code: u32,
    pub attacks: Vec<Attack>,
    /// Damage types this mob reacts to specially, e.g. { "Fire": "immune" }.
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub affinities: HashMap<DamageType, Affinity>,
}

impl Mob {
    /// Pick one of this mob's attacks at random (each equally likely).
    pub fn choose_attack<'a>(&'a self, rng: &mut impl Rng) -> Option<&'a Attack> {
        self.attacks.choose(rng)
    }

    /// Checks the data rules that serde can't enforce on its own.
    pub fn validate(&self) -> Result<(), String> {
        if self.attacks.is_empty() {
            return Err(format!("mob '{}' has no attacks", self.id));
        }
        if self.max_hits == 0 {
            return Err(format!("mob '{}' has max_hits of 0", self.id));
        }
        for a in &self.attacks {
            if a.rate == 0 {
                return Err(format!("mob '{}': attack '{}' has a rate of 0", self.id, a.name));
            }
        }
        Ok(())
    }
}

impl fmt::Display for Mob {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{} (Lv {}, {} hits)", self.name, self.level, self.max_hits)
    }
}