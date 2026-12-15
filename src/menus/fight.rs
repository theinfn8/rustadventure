//! The player's basic attack and what happens when an enemy falls.

use crate::app::App;
use crate::character::xp_for_kill;
use crate::combat::{Affinity, Hit, Status};
use crate::dungeon::RoomEvent;

use super::*;

pub(super) fn attack(app: &mut App) {
    // Still recovering from the last swing: ignore the key press.
    if app.attack_cooldown > 0 {
        return;
    }
    let Some(enemy) = app.active_enemy.as_mut() else {
        end_event(app);
        return;
    };

    let rate = app.character.attack_rate();
    app.attack_cooldown = rate;
    app.attack_cooldown_max = rate;

    let mut damage = app.character.attack_damage();
    if app.run.as_ref().is_some_and(|run| run.statuses.has(Status::Weakened)) {
        for d in &mut damage {
            d.amount = d.amount.div_ceil(2);
        }
    }
    let hits = enemy.take_hits(&damage);
    let total: u32 = hits.iter().map(|h| h.dealt).sum();
    app.log.log(format!(
        "You hit the {} for {} damage! ({}/{} hits left)",
        enemy.name(),
        total,
        enemy.current_hits,
        enemy.max_hits(),
    ));
    // Only the interesting parts get their own line, so normal hits stay short.
    for hit in &hits {
        if let Some(line) = affinity_message(enemy.name(), hit) {
            app.log.log(line);
        }
    }

    if enemy.is_dead() {
        enemy_defeated(app);
    }
}

/// The current enemy has been defeated: say so, and leave its loot hidden in the room.
pub(super) fn enemy_defeated(app: &mut App) {
    let Some(enemy) = app.active_enemy.as_ref() else { return };
    let template = enemy.template;
    // Bosses get their own defeat text; everything else gets the generic line.
    let boss_text = match app.run.as_ref().and_then(|run| run.deck.current()).map(|r| r.event) {
        Some(RoomEvent::Boss(boss)) => Some(boss.defeat_text.as_str()),
        _ => None,
    };
    match boss_text {
        Some(text) => app.log.log(text),
        None => app.log.log(format!("The {} is defeated!", template.name)),
    }
    gain_xp(app, xp_for_kill(template.level, boss_text.is_some()));
    // Whatever it carried is left in the room, waiting to be searched for.
    leave_treasure(app, template.treasure_code, template.level);
    end_event(app);
}

/// Add XP to the run's pool. The first time banked XP plus this run's would
/// reach the next level, warn that anything more will be wasted until the
/// level is raised at the Guild.
pub(super) fn gain_xp(app: &mut App, amount: u32) {
    let Some(run) = app.run.as_mut() else { return };
    run.xp += amount;
    app.log.loot(format!("+{amount} XP ({} this run)", run.xp));
    let c = &app.character;
    if !run.xp_full_warned && c.xp + run.xp >= c.xp_needed() {
        run.xp_full_warned = true;
        app.log.warn(format!(
            "You've learned all the dungeon can teach you for now. The Guild can raise you to level {}.",
            c.level + 1
        ));
    }
}

/// A combat log line explaining an affinity, or None for a normal hit.
pub(super) fn affinity_message(name: &str, hit: &Hit) -> Option<String> {
    let kind = hit.damage.damage_type.to_string().to_lowercase();
    match hit.affinity? {
        Affinity::Immune => Some(format!("The {name} is unaffected by the {kind} damage!")),
        Affinity::Resistant => Some(format!("The {name} resists the {kind} damage.")),
        Affinity::Weak => Some(format!("The {kind} damage strikes a weak spot!")),
    }
}