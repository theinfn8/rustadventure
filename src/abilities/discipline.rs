use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use super::Ability;
use crate::character::Skills;

fn one() -> u32 {
    1
}

/// A themed group of abilities, as written in data/disciplines/*.json.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Discipline {
    pub id: String,
    pub name: String,
    pub codex: String,
    /// Ability ids, in the order the trainer lists them.
    pub abilities: Vec<String>,
    /// Gold to buy access at a trainer. Not charged when chosen at character creation.
    pub cost: u32,
    /// Character level needed to buy it.
    #[serde(default = "one")]
    pub min_level: u32,
    /// Only on disciplines offered at character creation: the starting skills.
    /// Buying a discipline later never adds skills.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub starting_skills: Option<Skills>,
}

impl Discipline {
    pub fn is_starting_choice(&self) -> bool {
        self.starting_skills.is_some()
    }

    pub fn validate(&self, abilities: &HashMap<String, Ability>) -> Result<(), String> {
        let err = |e: String| format!("'{}': {e}", self.id);
        if self.abilities.is_empty() {
            return Err(err("has no abilities".into()));
        }
        if self.min_level == 0 {
            return Err(err("min_level must be at least 1".into()));
        }
        let mut seen = HashSet::new();
        for id in &self.abilities {
            if !abilities.contains_key(id) {
                return Err(err(format!("unknown ability '{id}'")));
            }
            if !seen.insert(id) {
                return Err(err(format!("lists ability '{id}' twice")));
            }
        }
        if let Some(s) = self.starting_skills {
            if [s.combat, s.defense, s.arcana, s.thievery].iter().any(|&n| n < 0) {
                return Err(err("starting_skills can't be negative".into()));
            }
        }
        Ok(())
    }
}

/// One discipline a town's trainer teaches, and how far (town.json "trainer").
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrainerOffer {
    pub discipline: String,
    /// The highest rank this trainer can train the discipline's abilities to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_rank: Option<u32>,
    /// Only abilities whose min_level is at or below this are taught here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_ability_level: Option<u32>,
}

impl TrainerOffer {
    /// Whether this trainer teaches `ability` (from this offer's discipline).
    pub fn teaches(&self, ability: &Ability) -> bool {
        self.max_ability_level.is_none_or(|max| ability.min_level <= max)
    }

    /// The highest rank this trainer can train `ability` to.
    pub fn rank_limit(&self, ability: &Ability) -> u32 {
        let max = ability.max_rank();
        self.max_rank.map_or(max, |limit| limit.min(max))
    }
}

/// Checks a town's trainer list against the loaded disciplines.
pub fn validate_trainer(
    offers: &[TrainerOffer],
    disciplines: &HashMap<String, Discipline>,
) -> Result<(), String> {
    let mut seen = HashSet::new();
    for offer in offers {
        if !disciplines.contains_key(&offer.discipline) {
            return Err(format!("trainer: unknown discipline '{}'", offer.discipline));
        }
        if !seen.insert(&offer.discipline) {
            return Err(format!("trainer: '{}' is listed twice", offer.discipline));
        }
        if offer.max_rank == Some(0) {
            return Err(format!("trainer: '{}' has max_rank 0", offer.discipline));
        }
    }
    Ok(())
}