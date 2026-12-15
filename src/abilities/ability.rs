use std::collections::{BTreeMap, HashSet};

use serde::{Deserialize, Serialize};

use super::Condition;
use crate::character::Skill;
use crate::combat::DamageType;
use crate::items::Effect;

/// No ability's cooldown can drop below this many ticks, however high its rank.
pub const MIN_COOLDOWN: u32 = 8;
/// Uses needed to be ready for rank r, when an ability has no `rank_at` list:
/// RANK_USES_STEP × (r - 1)², so 10, 40, 90, ...
pub const RANK_USES_STEP: u32 = 10;
/// Gold to train rank r, when an ability has no `train_cost` list:
/// TRAIN_COST_STEP × (r - 1)², so 50, 200, 450, ...
pub const TRAIN_COST_STEP: u32 = 50;

fn one() -> u32 {
    1
}

/// Which slot row an ability goes in, and how it fires.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AbilityKind {
    /// Used against the enemy. Starts the attack cooldown.
    Attack,
    /// Turned on and left on; triggers when you're hit. No cooldown.
    Defense,
    /// Anything else you activate. Starts the attack cooldown.
    Misc,
}

/// Points taken from one of the run's pools.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SkillCost {
    pub skill: Skill,
    pub amount: i32,
}

/// An effect at rank 1, plus how much its amount grows with each rank above that.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScaledEffect {
    #[serde(flatten)]
    pub effect: Effect,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub per_rank: i32,
}

fn is_zero(n: &i32) -> bool {
    *n == 0
}

/// An ability, as written in data/abilities/*.json. Read-only; what a character
/// has learned (rank, uses) is kept on the character.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Ability {
    pub id: String,
    pub name: String,
    pub codex: String,
    pub kind: AbilityKind,
    /// Character level needed to learn it.
    #[serde(default = "one")]
    pub min_level: u32,
    /// Taken from the run's pools on each use (each trigger, for a defense).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cost: Vec<SkillCost>,
    /// Attack and misc only: ticks before the next attack or ability.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cooldown: Option<u32>,
    /// Added to the cooldown for each rank above 1; usually negative.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub cooldown_per_rank: i32,
    /// Defense only: the damage types that trigger it. Empty means every type.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub guards: Vec<DamageType>,
    /// Checked on every use, e.g. "needs a dagger", "no heavy armor".
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub requirements: Vec<Condition>,
    /// What it does at rank 1.
    pub effects: Vec<ScaledEffect>,
    /// Extra effects gained at a rank, e.g. { "3": [...] }. Kept at higher ranks.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub rank_bonus: BTreeMap<u32, Vec<Effect>>,
    /// Total uses needed to be ready for rank 2, 3, ... (one entry per rank above 1).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rank_at: Option<Vec<u32>>,
    /// Gold to train rank 2, 3, ... (one entry per rank above 1).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub train_cost: Option<Vec<u32>>,
    /// Highest rank. Defaults to the length of rank_at or train_cost + 1, or 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_rank: Option<u32>,
    /// Log line when used (or triggered). "{enemy}" is replaced by the enemy's name.
    pub use_text: String,
}

impl Ability {
    pub fn max_rank(&self) -> u32 {
        self.max_rank
            .or(self.rank_at.as_ref().map(|r| r.len() as u32 + 1))
            .or(self.train_cost.as_ref().map(|t| t.len() as u32 + 1))
            .unwrap_or(1)
    }

    /// Total uses needed before `rank` can be trained. None past the max rank.
    pub fn uses_for_rank(&self, rank: u32) -> Option<u32> {
        if rank < 2 || rank > self.max_rank() {
            return None;
        }
        let step = rank - 1;
        Some(match &self.rank_at {
            Some(list) => list[(step - 1) as usize],
            None => RANK_USES_STEP * step * step,
        })
    }

    /// Gold to train `rank`. None past the max rank.
    pub fn train_cost_for(&self, rank: u32) -> Option<u32> {
        if rank < 2 || rank > self.max_rank() {
            return None;
        }
        let step = rank - 1;
        Some(match &self.train_cost {
            Some(list) => list[(step - 1) as usize],
            None => TRAIN_COST_STEP * step * step,
        })
    }

    /// The cooldown at a rank, never below MIN_COOLDOWN. None for defenses.
    pub fn cooldown_at(&self, rank: u32) -> Option<u32> {
        let base = self.cooldown? as i64;
        let ticks = base + self.cooldown_per_rank as i64 * (rank.max(1) - 1) as i64;
        Some(ticks.max(MIN_COOLDOWN as i64) as u32)
    }

    /// Everything the ability does at a rank: the scaled effects, then any rank bonuses.
    pub fn effects_at(&self, rank: u32) -> Vec<Effect> {
        let extra = (rank.max(1) - 1) as i32;
        let mut out: Vec<Effect> =
            self.effects.iter().map(|s| scaled(&s.effect, s.per_rank * extra)).collect();
        for (_, bonus) in self.rank_bonus.range(..=rank) {
            out.extend(bonus.iter().cloned());
        }
        out
    }

    /// Defense only: whether an attack of this type triggers it.
    pub fn guards_against(&self, damage_type: DamageType) -> bool {
        self.guards.is_empty() || self.guards.contains(&damage_type)
    }

    /// Checks that the ability makes sense; errors name the ability.
    pub fn validate(&self, known_tags: &HashSet<String>) -> Result<(), String> {
        self.check(known_tags).map_err(|e| format!("'{}': {e}", self.id))
    }

    fn check(&self, known_tags: &HashSet<String>) -> Result<(), String> {
        if self.effects.is_empty() {
            return Err("has no effects".into());
        }
        if self.min_level == 0 {
            return Err("min_level must be at least 1".into());
        }
        for c in &self.cost {
            if c.amount <= 0 {
                return Err(format!("cost for {:?} must be more than 0", c.skill));
            }
        }

        // Kind-specific fields.
        match self.kind {
            AbilityKind::Attack | AbilityKind::Misc => {
                if self.cooldown.is_none() {
                    return Err("attack and misc abilities need a cooldown".into());
                }
                if !self.guards.is_empty() {
                    return Err("only defenses have guards".into());
                }
            }
            AbilityKind::Defense => {
                if self.cooldown.is_some() || self.cooldown_per_rank != 0 {
                    return Err("defenses have no cooldown".into());
                }
            }
        }
        if self.kind == AbilityKind::Attack
            && !self.effects.iter().any(|s| matches!(s.effect, Effect::Damage { .. }))
        {
            return Err("an attack needs at least one damage effect".into());
        }

        // Which effects make sense for this kind of ability.
        let all_effects =
            self.effects.iter().map(|s| &s.effect).chain(self.rank_bonus.values().flatten());
        for effect in all_effects {
            if !allowed(self.kind, effect) {
                return Err(format!("{} effects can't be used on a {:?} ability", effect_name(effect), self.kind));
            }
        }
        for s in &self.effects {
            if s.per_rank != 0 && !has_amount(&s.effect) {
                return Err(format!("{} effects have no amount, so per_rank can't apply", effect_name(&s.effect)));
            }
        }

        // Ranks: the lists must agree, and thresholds must go up.
        let max = self.max_rank();
        if max == 0 {
            return Err("max_rank must be at least 1".into());
        }
        let needed = (max - 1) as usize;
        if let Some(list) = &self.rank_at {
            if list.len() != needed {
                return Err(format!("rank_at has {} entries but max rank {max} needs {needed}", list.len()));
            }
            if list.windows(2).any(|w| w[1] <= w[0]) || list.first() == Some(&0) {
                return Err("rank_at must be above 0 and go up with each rank".into());
            }
        }
        if let Some(list) = &self.train_cost {
            if list.len() != needed {
                return Err(format!("train_cost has {} entries but max rank {max} needs {needed}", list.len()));
            }
        }
        for &rank in self.rank_bonus.keys() {
            if rank < 2 || rank > max {
                return Err(format!("rank_bonus for rank {rank}, but ranks run 2 to {max}"));
            }
        }

        for condition in &self.requirements {
            condition.validate(known_tags)?;
        }
        Ok(())
    }
}

/// The effect with `bonus` added to its amount (never below 0 where the amount
/// can't be negative). Effects without an amount are returned unchanged.
fn scaled(effect: &Effect, bonus: i32) -> Effect {
    let add = |n: u32| (n as i64 + bonus as i64).max(0) as u32;
    match effect.clone() {
        Effect::Damage { amount, damage_type } => Effect::Damage { amount: add(amount), damage_type },
        Effect::Heal { amount } => Effect::Heal { amount: add(amount) },
        Effect::Defend { amount, damage_type } => Effect::Defend { amount: amount + bonus, damage_type },
        Effect::Skill { amount, skill } => Effect::Skill { amount: amount + bonus, skill },
        Effect::Capacity { slots } => Effect::Capacity { slots: add(slots) },
        other => other,
    }
}

fn has_amount(effect: &Effect) -> bool {
    !matches!(effect, Effect::Cure { .. } | Effect::Custom { .. })
}

/// What each kind of ability may do. Anything else is refused at load time.
fn allowed(kind: AbilityKind, effect: &Effect) -> bool {
    match (kind, effect) {
        (_, Effect::Custom { .. }) => true,
        (_, Effect::Capacity { .. }) => false,
        // A defense reduces the hit, and can strike back, heal, or refill a pool.
        (AbilityKind::Defense, Effect::Cure { .. }) => false,
        (AbilityKind::Defense, _) => true,
        // Attack and misc: everything except armor.
        (_, Effect::Defend { .. }) => false,
        _ => true,
    }
}

fn effect_name(effect: &Effect) -> &'static str {
    match effect {
        Effect::Damage { .. } => "damage",
        Effect::Heal { .. } => "heal",
        Effect::Defend { .. } => "defend",
        Effect::Skill { .. } => "skill",
        Effect::Capacity { .. } => "capacity",
        Effect::Cure { .. } => "cure",
        Effect::Custom { .. } => "custom",
    }
}