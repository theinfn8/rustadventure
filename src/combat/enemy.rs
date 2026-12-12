use crate::combat::{Damage, Hit, Impact};
use crate::data;
use crate::combat::{Attack, DamageType, Mob};
use rand::Rng;

/// Something that happened during an enemy's tick, for the game to display or apply.
#[derive(Debug, Clone, PartialEq)]
pub enum EnemyEvent {
    /// Halfway through the attack timer: warn the player.
    Prep { text: String },
    /// Timer finished: the attack lands.
    Attack {
        text: String,
        damage: u32,
        damage_type: DamageType,
        /// Extra effects of the attack (poison, skill drain...).
        effects: &'static [Impact],
    },
}

/// An attack that has been chosen and is counting down.
#[derive(Debug, Clone)]
struct PendingAttack {
    attack: &'static Attack,
    ticks: u32,
}

/// A live enemy in a fight, built from a read-only Mob template.
#[derive(Debug, Clone)]
pub struct Enemy {
    pub template: &'static Mob,
    pub current_hits: u32,
    pending: Option<PendingAttack>,
}

impl Enemy {
    /// Create a fresh enemy from any mob template (regular mob or boss).
    pub fn new(template: &'static Mob) -> Self {
        Self { template, current_hits: template.max_hits, pending: None }
    }

    /// Create a regular mob by ID from mobs.json.
    pub fn spawn(id: &str) -> Option<Self> {
        data::mob(id).map(Self::new)
    }

    pub fn name(&self) -> &str {
        &self.template.name
    }

    pub fn max_hits(&self) -> u32 {
        self.template.max_hits
    }

    pub fn is_dead(&self) -> bool {
        self.current_hits == 0
    }

    /// Reduce hits, never below 0. A dead enemy stops attacking.
    pub fn take_damage(&mut self, amount: u32) {
        self.current_hits = self.current_hits.saturating_sub(amount);
        if self.is_dead() {
            self.pending = None;
        }
    }

    /// Apply one damage component, adjusted by this mob's affinity for its type.
    pub fn take_hit(&mut self, damage: Damage) -> Hit {
        let affinity = self.template.affinities.get(&damage.damage_type).copied();
        let dealt = match affinity {
            Some(a) => a.apply(damage.amount),
            None => damage.amount,
        };
        self.take_damage(dealt);
        Hit { damage, dealt, affinity }
    }

    /// Apply every component of an attack, one at a time.
    pub fn take_hits(&mut self, damages: &[Damage]) -> Vec<Hit> {
        damages.iter().map(|d| self.take_hit(*d)).collect()
    }

    /// Restore hits, never above max.
    pub fn heal(&mut self, amount: u32) {
        self.current_hits = (self.current_hits + amount).min(self.max_hits());
    }

    /// The attack currently winding up, if any (e.g. to show in the UI).
    pub fn pending_attack(&self) -> Option<&'static Attack> {
        self.pending.as_ref().map(|p| p.attack)
    }

    /// Ticks left before the pending attack lands.
    pub fn ticks_remaining(&self) -> Option<u32> {
        self.pending
            .as_ref()
            .map(|p| p.attack.rate.saturating_sub(p.ticks))
    }

    /// Advance one game tick (~0.1 s). Call this once per tick from your game loop.
    ///
    /// If no attack is pending, one is chosen and its timer starts. When the timer
    /// reaches half of the attack's rate, a `Prep` event is returned; when it reaches
    /// the full rate, an `Attack` event is returned and the next tick picks a new attack.
    pub fn tick(&mut self, rng: &mut impl Rng) -> Option<EnemyEvent> {
        if self.is_dead() {
            return None;
        }

        if self.pending.is_none() {
            let attack = self.template.choose_attack(rng)?;
            self.pending = Some(PendingAttack { attack, ticks: 0 });
        }

        let pending = self.pending.as_mut()?;
        pending.ticks += 1;
        let attack = pending.attack;

        if pending.ticks >= attack.rate {
            self.pending = None;
            return Some(EnemyEvent::Attack {
                text: attack.attack_text(self.name()),
                damage: attack.damage,
                damage_type: attack.damage_type,
                effects: &attack.effects,
            });
        }

        if pending.ticks == attack.prep_tick() {
            return Some(EnemyEvent::Prep {
                text: attack.prep_text.clone(),
            });
        }

        None
    }
}