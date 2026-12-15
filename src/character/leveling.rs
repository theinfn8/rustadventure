//! Character levels: the XP curve, the gold cost, and what a level gives.
//!
//! XP to the next level is XP_BASE × level^XP_EXPONENT, so fights per level rise
//! slowly (about 10 at level 1, 60 at level 40, against mobs of your own level).
//! Past SOFT_CAP_START each level also costs SOFT_CAP_GROWTH times more than the
//! last, which turns into a wall around level 50: about 220 fights for level 50,
//! 750 for level 60. There's no hard cap, but few will get far past it.

use super::{Character, Skill};

pub const XP_BASE: f64 = 100.0;
pub const XP_EXPONENT: f64 = 1.5;
pub const SOFT_CAP_START: u32 = 40;
pub const SOFT_CAP_GROWTH: f64 = 1.12;
/// Gold to reach level N is N × this.
pub const GOLD_PER_LEVEL: u32 = 10;
/// XP for defeating a mob is its level × this.
pub const XP_PER_MOB_LEVEL: u32 = 10;
/// Bosses give this many times a normal mob's XP.
pub const BOSS_XP_MULTIPLIER: u32 = 5;

/// XP needed to go from `level` to the next one.
pub fn xp_to_next(level: u32) -> u32 {
    let level = level.max(1);
    let mut xp = XP_BASE * (level as f64).powf(XP_EXPONENT);
    if level > SOFT_CAP_START {
        xp *= SOFT_CAP_GROWTH.powi((level - SOFT_CAP_START) as i32);
    }
    xp.round().min(u32::MAX as f64) as u32
}

/// Gold to raise a character from `level` to the next one.
pub fn level_cost(level: u32) -> u32 {
    (level + 1) * GOLD_PER_LEVEL
}

/// XP for defeating a mob of this level.
pub fn xp_for_kill(mob_level: u32, boss: bool) -> u32 {
    let xp = mob_level.max(1) * XP_PER_MOB_LEVEL;
    if boss { xp * BOSS_XP_MULTIPLIER } else { xp }
}

/// Where a level's point goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LevelReward {
    Hits,
    Skill(Skill),
}

impl LevelReward {
    pub const ALL: [LevelReward; 5] = [
        LevelReward::Hits,
        LevelReward::Skill(Skill::Combat),
        LevelReward::Skill(Skill::Defense),
        LevelReward::Skill(Skill::Arcana),
        LevelReward::Skill(Skill::Thievery),
    ];

    pub fn name(self) -> String {
        match self {
            LevelReward::Hits => "Hits".to_string(),
            LevelReward::Skill(skill) => format!("{skill:?}"),
        }
    }
}

impl Character {
    /// XP needed for the next level.
    pub fn xp_needed(&self) -> u32 {
        xp_to_next(self.level)
    }

    /// Enough XP to raise a level (the gold is checked at the Guild).
    pub fn can_level(&self) -> bool {
        self.xp >= self.xp_needed()
    }

    /// Add a run's XP. XP stops at the next level's threshold until the level is
    /// bought. Returns (kept, lost).
    pub fn bank_xp(&mut self, amount: u32) -> (u32, u32) {
        let room = self.xp_needed().saturating_sub(self.xp);
        let kept = amount.min(room);
        self.xp += kept;
        (kept, amount - kept)
    }

    /// The base value a reward would raise: max hits, or the base skill.
    pub fn reward_value(&self, reward: LevelReward) -> i32 {
        match reward {
            LevelReward::Hits => self.max_hits as i32,
            LevelReward::Skill(skill) => self.skills.get(skill),
        }
    }

    /// Go up a level and add the point. Costs and checks are the Guild's job.
    pub fn raise_level(&mut self, reward: LevelReward) {
        self.xp = self.xp.saturating_sub(self.xp_needed());
        self.level += 1;
        match reward {
            LevelReward::Hits => {
                self.max_hits += 1;
                self.current_hits += 1;
            }
            LevelReward::Skill(skill) => *self.skills.get_mut(skill) += 1,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curve() {
        assert_eq!(xp_to_next(1), 100);
        assert_eq!(xp_to_next(10), 3162);
        assert!(xp_to_next(50) > 4 * xp_to_next(40)); // the wall
        assert_eq!(level_cost(1), 20);
        assert_eq!(xp_for_kill(3, false), 30);
        assert_eq!(xp_for_kill(5, true), 250);
    }

    #[test]
    fn xp_stops_at_the_threshold() {
        let mut c = Character::new("Test");
        assert_eq!(c.bank_xp(60), (60, 0));
        assert_eq!(c.bank_xp(60), (40, 20));
        assert!(c.can_level());
        assert_eq!(c.bank_xp(10), (0, 10));

        let hits = c.max_hits;
        c.raise_level(LevelReward::Hits);
        assert_eq!((c.level, c.xp, c.max_hits), (2, 0, hits + 1));
        c.xp = 283;
        let arcana = c.skills.arcana;
        c.raise_level(LevelReward::Skill(Skill::Arcana));
        assert_eq!((c.level, c.skills.arcana), (3, arcana + 1));
    }
}
