//! Everything about fighting: damage and affinities, statuses, the effects a
//! hit can have, mob templates and the live enemies built from them.

mod damage;
mod enemy;
mod mob;
mod status;

pub use damage::{Affinity, Damage, DamageType, Hit};
pub use enemy::{Enemy, EnemyEvent};
pub use mob::{Attack, Mob};
pub use status::{Status, Statuses, POISON_DAMAGE};

use serde::{Deserialize, Serialize};

use crate::character::Skill;

/// Something a hit does to the player, shared by traps and mob attacks.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Impact {
    /// Typed damage, reduced by armor.
    Damage { amount: u32, damage_type: DamageType },
    /// Take points from one of the run's skill pools (never below 0).
    DrainSkill { skill: Skill, amount: i32 },
    /// Gain a status for a number of rooms.
    Status { status: Status, rooms: u32 },
    /// Lose a percentage of the gold being carried.
    StealGold { percent: u32 },
}