//! What a character has learned: disciplines owned and abilities with their
//! rank and progress toward the next one.

use serde::{Deserialize, Serialize};

use super::Character;
use crate::abilities::{Ability, AbilityKind, Discipline};

/// Slots in each row: keys 1-4 for actions, 5-8 for wards.
pub const SLOT_COUNT: usize = 4;

/// The two rows of ability slots.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlotRow {
    /// Attack and misc abilities: activated, and share the attack cooldown.
    Actions,
    /// Defense abilities: one is on at a time, triggered when you're hit.
    Wards,
}

impl SlotRow {
    pub fn fits(self, kind: AbilityKind) -> bool {
        match self {
            SlotRow::Actions => matches!(kind, AbilityKind::Attack | AbilityKind::Misc),
            SlotRow::Wards => kind == AbilityKind::Defense,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            SlotRow::Actions => "Actions",
            SlotRow::Wards => "Wards",
        }
    }

    /// The hotkey number of the row's first slot.
    pub fn first_key(self) -> usize {
        match self {
            SlotRow::Actions => 1,
            SlotRow::Wards => 1 + SLOT_COUNT,
        }
    }
}

/// The highest ability rank a character of this level can train to.
pub fn rank_cap_for_level(level: u32) -> u32 {
    1 + level / 2
}

/// An ability the character knows.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LearnedAbility {
    pub id: String,
    pub rank: u32,
    /// Total uses so far. Stops counting once the next rank is ready to train.
    pub uses: u32,
}

impl LearnedAbility {
    pub fn template(&self) -> &'static Ability {
        crate::data::ability(&self.id).expect("learned abilities are validated")
    }

    /// Uses needed for the next rank, or None at the ability's max rank.
    pub fn next_rank_uses(&self) -> Option<u32> {
        self.template().uses_for_rank(self.rank + 1)
    }

    /// The name with its rank, e.g. "Fire Bolt" at rank 1, "Fire Bolt III" at rank 3.
    pub fn display_name(&self) -> String {
        let name = &self.template().name;
        match roman(self.rank) {
            Some(numeral) if self.rank > 1 => format!("{name} {numeral}"),
            _ => name.clone(),
        }
    }

    /// Enough uses to train the next rank.
    pub fn ready_to_train(&self) -> bool {
        self.next_rank_uses().is_some_and(|needed| self.uses >= needed)
    }

    /// Count one use. Returns true when this use made the next rank ready.
    pub fn add_use(&mut self) -> bool {
        match self.next_rank_uses() {
            Some(needed) if self.uses < needed => {
                self.uses += 1;
                self.uses == needed
            }
            _ => false, // ready already, or at max rank: stop counting
        }
    }
}

impl Character {
    pub fn has_discipline(&self, id: &str) -> bool {
        self.disciplines.iter().any(|d| d == id)
    }

    pub fn learned(&self, id: &str) -> Option<&LearnedAbility> {
        self.abilities.iter().find(|a| a.id == id)
    }

    pub fn learned_mut(&mut self, id: &str) -> Option<&mut LearnedAbility> {
        self.abilities.iter_mut().find(|a| a.id == id)
    }

    /// Add a discipline (no cost or checks; the trainer handles those).
    pub fn add_discipline(&mut self, discipline: &Discipline) {
        if !self.has_discipline(&discipline.id) {
            self.disciplines.push(discipline.id.clone());
        }
    }

    pub fn slots(&self, row: SlotRow) -> &[Option<String>; SLOT_COUNT] {
        match row {
            SlotRow::Actions => &self.action_slots,
            SlotRow::Wards => &self.ward_slots,
        }
    }

    /// The learned ability in a slot, if any.
    pub fn slotted(&self, row: SlotRow, index: usize) -> Option<&LearnedAbility> {
        self.slots(row).get(index)?.as_deref().and_then(|id| self.learned(id))
    }

    /// Put an ability in a slot, or empty it with None. An ability already in
    /// another slot of the row moves, so it's never in two slots at once.
    pub fn set_slot(&mut self, row: SlotRow, index: usize, id: Option<&str>) {
        let slots = match row {
            SlotRow::Actions => &mut self.action_slots,
            SlotRow::Wards => &mut self.ward_slots,
        };
        if let Some(id) = id {
            for slot in slots.iter_mut() {
                if slot.as_deref() == Some(id) {
                    *slot = None;
                }
            }
        }
        if let Some(slot) = slots.get_mut(index) {
            *slot = id.map(str::to_string);
        }
    }

    /// Learn an ability at rank 1. Does nothing if it's already known.
    pub fn learn(&mut self, ability: &Ability) {
        if self.learned(&ability.id).is_none() {
            self.abilities.push(LearnedAbility { id: ability.id.clone(), rank: 1, uses: 0 });
        }
    }
}

/// Roman numerals for ranks, up to 20.
fn roman(n: u32) -> Option<&'static str> {
    const NUMERALS: [&str; 20] = [
        "I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX", "X",
        "XI", "XII", "XIII", "XIV", "XV", "XVI", "XVII", "XVIII", "XIX", "XX",
    ];
    NUMERALS.get(n.checked_sub(1)? as usize).copied()
}
