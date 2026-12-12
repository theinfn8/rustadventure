use serde::Deserialize;

use crate::combat::Impact;
use crate::character::Skill;

/// Decides which counters make sense, and how they're worded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TrapKind {
    Mechanical,
    Magic,
}

/// When the trap springs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrapTrigger {
    /// As soon as the room is entered.
    OnEnter,
    /// When the player searches the room. Until then the room looks quiet.
    OnSearch,
}

/// What a counter does when paid for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CounterResult {
    /// Stop the trap completely. Whatever it guarded may be found by searching.
    Disarm,
    /// Take the trap's effects at half strength.
    Brace,
    /// Get clear of it entirely, but leave whatever it guarded behind.
    Dodge,
}

/// One way to respond to a sprung trap, and what it costs from the run's skill pools.
#[derive(Debug, Clone, Deserialize)]
pub struct Counter {
    pub skill: Skill,
    pub cost: i32,
    pub result: CounterResult,
}

impl Counter {
    /// Hint bar label, e.g. "(D)isarm: 1 Thievery".
    pub fn label(&self, kind: TrapKind) -> String {
        let action = match (self.result, kind) {
            (CounterResult::Disarm, TrapKind::Mechanical) => "(D)isarm",
            (CounterResult::Disarm, TrapKind::Magic) => "(D)ispel",
            (CounterResult::Brace, _) => "(B)race",
            (CounterResult::Dodge, _) => "(E)vade",
        };
        format!("{action}: {} {:?}", self.cost, self.skill)
    }

    /// The hotkey for this counter's result.
    pub fn key(&self) -> char {
        match self.result {
            CounterResult::Disarm => 'd',
            CounterResult::Brace => 'b',
            CounterResult::Dodge => 'e',
        }
    }
}

/// Loot a trap may have been guarding, found by searching after it's disarmed.
#[derive(Debug, Clone, Deserialize)]
pub struct TrapTreasure {
    pub code: u32,
    /// Percent chance.
    pub chance: u32,
}

/// A trap template, loaded from a town's traps.json.
#[derive(Debug, Clone, Deserialize)]
pub struct Trap {
    pub id: String,
    pub name: String,
    pub codex: String,
    /// The floor level it appears on (like a mob's level).
    pub level: u32,
    pub kind: TrapKind,
    pub trigger: TrapTrigger,
    /// The warning shown the moment the trap springs.
    pub trigger_text: String,
    /// Ticks (~0.1 s) from springing until it goes off.
    pub rate: u32,
    /// What happens to the player when it goes off.
    pub effects: Vec<Impact>,
    /// Ways to respond before it goes off. Waiting it out is always possible.
    #[serde(default)]
    pub counters: Vec<Counter>,
    #[serde(default)]
    pub treasure: Option<TrapTreasure>,
}

impl Trap {
    pub fn validate(&self) -> Result<(), String> {
        if self.rate == 0 {
            return Err(format!("trap '{}' has a rate of 0", self.id));
        }
        let mut keys = std::collections::HashSet::new();
        for counter in &self.counters {
            if !keys.insert(counter.key()) {
                return Err(format!("trap '{}' has two counters with the same result", self.id));
            }
            if counter.cost < 0 {
                return Err(format!("trap '{}' has a counter with a negative cost", self.id));
            }
        }
        Ok(())
    }
}

/// A trap that has sprung and is counting down.
#[derive(Debug, Clone, Copy)]
pub struct ActiveTrap {
    pub trap: &'static Trap,
    pub ticks_left: u32,
}

impl ActiveTrap {
    pub fn new(trap: &'static Trap) -> Self {
        Self { trap, ticks_left: trap.rate }
    }
}

/// The trap's effects at half strength, for bracing: damage and drains halved
/// (rounded up), statuses last half as long (at least one room), half as much gold.
pub fn halved(effects: &[Impact]) -> Vec<Impact> {
    effects
        .iter()
        .map(|effect| match effect {
            Impact::Damage { amount, damage_type } => {
                Impact::Damage { amount: amount.div_ceil(2), damage_type: *damage_type }
            }
            Impact::DrainSkill { skill, amount } => {
                Impact::DrainSkill { skill: *skill, amount: (amount + 1) / 2 }
            }
            Impact::Status { status, rooms } => {
                Impact::Status { status: *status, rooms: rooms.div_ceil(2).max(1) }
            }
            Impact::StealGold { percent } => Impact::StealGold { percent: percent / 2 },
        })
        .collect()
}