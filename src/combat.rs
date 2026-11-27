use serde::{Deserialize, Serialize};

use crate::mob::DamageType;
use crate::skill::Skill;

/// One component of an attack: this much damage of this type.
/// A flaming dagger's swing is two of these: some Physical and some Fire.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Damage {
    pub amount: u32,
    pub damage_type: DamageType,
}

impl Damage {
    pub fn new(amount: u32, damage_type: DamageType) -> Self {
        Self { amount, damage_type }
    }
}

/// How a mob reacts to one damage type. Types a mob doesn't list take normal damage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Affinity {
    /// Takes no damage.
    Immune,
    /// Takes half, rounded up, so a resisted hit always does at least 1.
    Resistant,
    /// Takes 1.5 times as much, rounded up, so a weakness always adds at least 1.
    Weak,
}

impl Affinity {
    /// The damage that actually lands after this affinity.
    pub fn apply(self, amount: u32) -> u32 {
        match self {
            Affinity::Immune => 0,
            Affinity::Resistant => amount.div_ceil(2),
            Affinity::Weak => (amount * 3).div_ceil(2),
        }
    }
}

/// The result of one damage component landing on an enemy.
#[derive(Debug, Clone, Copy)]
pub struct Hit {
    /// What was attempted.
    pub damage: Damage,
    /// What actually landed.
    pub dealt: u32,
    /// The affinity that changed it, if any.
    pub affinity: Option<Affinity>,
}

// ---- Statuses ----

/// Damage poison does each time the player moves on to another room.
pub const POISON_DAMAGE: u32 = 1;

/// A lasting condition from a trap or an attack. Statuses last a number of rooms,
/// so they can't simply be waited out in the room where they happened.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    /// Lose POISON_DAMAGE hits each time you move on to another room.
    Poisoned,
    /// Your attacks do half damage (rounded up).
    Weakened,
    /// You can't search rooms. (Later: also blocks abilities.)
    Confused,
}

impl Status {
    pub fn name(self) -> &'static str {
        match self {
            Status::Poisoned => "Poisoned",
            Status::Weakened => "Weakened",
            Status::Confused => "Confused",
        }
    }

    /// Shown when the status is gained.
    pub fn gained_text(self) -> &'static str {
        match self {
            Status::Poisoned => "Poison seeps into your blood.",
            Status::Weakened => "A deep weariness settles into your arms.",
            Status::Confused => "Your thoughts scatter like startled birds.",
        }
    }

    /// Shown when the status wears off.
    pub fn ended_text(self) -> &'static str {
        match self {
            Status::Poisoned => "The poison has run its course.",
            Status::Weakened => "Your strength returns.",
            Status::Confused => "Your head clears.",
        }
    }
}

/// A status and how many more rooms it lasts. 1 means "until you leave this room".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActiveStatus {
    pub status: Status,
    pub rooms_left: u32,
}

/// The statuses currently affecting the player. Kept in the DungeonRun, so they
/// all end when the run does.
#[derive(Debug, Clone, Default)]
pub struct Statuses {
    active: Vec<ActiveStatus>,
}

impl Statuses {
    /// Gain a status for `rooms` rooms. Gaining one you already have keeps the
    /// longer of the two durations.
    pub fn add(&mut self, status: Status, rooms: u32) {
        let rooms = rooms.max(1);
        match self.active.iter_mut().find(|a| a.status == status) {
            Some(existing) => existing.rooms_left = existing.rooms_left.max(rooms),
            None => self.active.push(ActiveStatus { status, rooms_left: rooms }),
        }
    }

    pub fn has(&self, status: Status) -> bool {
        self.active.iter().any(|a| a.status == status)
    }

    /// Remove one status. Returns true if it was active.
    pub fn remove(&mut self, status: Status) -> bool {
        let before = self.active.len();
        self.active.retain(|a| a.status != status);
        self.active.len() != before
    }

    /// Remove every status, returning the ones that were active.
    pub fn clear(&mut self) -> Vec<Status> {
        self.active.drain(..).map(|a| a.status).collect()
    }

    pub fn iter(&self) -> impl Iterator<Item = &ActiveStatus> {
        self.active.iter()
    }

    pub fn is_empty(&self) -> bool {
        self.active.is_empty()
    }

    /// Count down when the player leaves a room. Returns the statuses that ended.
    pub fn leave_room(&mut self) -> Vec<Status> {
        for a in &mut self.active {
            a.rooms_left = a.rooms_left.saturating_sub(1);
        }
        let ended = self.active.iter().filter(|a| a.rooms_left == 0).map(|a| a.status).collect();
        self.active.retain(|a| a.rooms_left > 0);
        ended
    }
}

// ---- Impacts ----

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