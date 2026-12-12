use serde::{Deserialize, Serialize};

use crate::character::Skill;
use crate::combat::Status;
use crate::combat::DamageType;

/// What an item does. Equipment effects (Damage on a weapon, Defend, Skill,
/// Capacity) apply while worn; consumables apply them when used.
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