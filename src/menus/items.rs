//! Using items, picking up loot, and the swap-or-leave prompt for a full bag.

use crate::app::{App, AppLocation, DungeonLocation};
use crate::combat::Damage;
use crate::items::{Effect, Item, ItemCategory, Loot};
use crate::character::InventoryItem;
use crate::ui::{Popup, PopupKind};

use super::*;

/// Gold goes into the character's purse and items into the bag. Carried gold is lost on death.
pub(super) fn collect_loot(app: &mut App, loot: Loot) {
    match loot {
        Loot::Gold(amount) => {
            app.character.gold += amount;
            app.log.loot(format!("You find {amount} gold."));
        }
        Loot::Item(item) => {
            let Some(entry) = InventoryItem::new(&item.id) else { return };
            match app.character.inventory.add(entry) {
                Ok(()) => app.log.loot(format!("You find: {}", item.name)),
                Err(entry) => {
                    app.log.loot(format!("You find: {} (your bag is full)", item.name));
                    app.pending_loot.push(entry);
                }
            }
        }
    }
}

/// The player picked an item in the inventory popup. Consumables are used;
/// anything else just shows its description.
pub(super) fn use_item(app: &mut App, index: usize) {
    let Some(entry) = app.character.inventory.get(index) else { return };
    let item = entry.template();

    if item.category() != ItemCategory::Consumable {
        app.log.log(format!("{}: {}", item.name, item.codex));
        if item.equip_to.is_some() {
            app.log.system("Gear is changed at the bank.");
        }
        return;
    }

    // Using something mid-fight takes as long as a swing.
    let in_fight = app.location == AppLocation::Dungeon(DungeonLocation::Monster);
    if in_fight && app.attack_cooldown > 0 {
        app.log.system("You're still recovering from your last action.");
        return;
    }
    if let Some(reason) = why_not_useful(app, item) {
        app.log.system(reason);
        return;
    }

    app.character.inventory.use_one(index);
    app.log.log(format!("You use the {}.", item.name));
    for effect in &item.effects {
        apply_item_effect(app, effect);
    }

    if in_fight {
        let rate = app.character.attack_rate();
        app.attack_cooldown = rate;
        app.attack_cooldown_max = rate;
    }
}

/// None if using the item now would do something; otherwise why it wouldn't,
/// so the item isn't wasted.
pub(super) fn why_not_useful(app: &App, item: &Item) -> Option<&'static str> {
    let run = app.run.as_ref();
    let mut reason = None;
    for effect in &item.effects {
        let useful = match effect {
            Effect::Heal { .. } => {
                reason.get_or_insert("You're already at full health.");
                app.character.current_hits < app.character.max_hits
            }
            Effect::Skill { skill, .. } => match run {
                None => {
                    reason.get_or_insert("That will only help you in the dungeon.");
                    false
                }
                Some(run) => {
                    reason.get_or_insert("Your skills are already at full strength.");
                    run.pools.get(*skill) < run.max_pools.get(*skill)
                }
            },
            Effect::Damage { .. } => {
                reason.get_or_insert("There's nothing here to use that on.");
                app.active_enemy.is_some()
            }
            Effect::Cure { status } => {
                reason.get_or_insert("You don't need curing.");
                run.is_some_and(|run| match status {
                    Some(s) => run.statuses.has(*s),
                    None => !run.statuses.is_empty(),
                })
            }
            _ => false,
        };
        if useful {
            return None;
        }
    }
    Some(reason.unwrap_or("That wouldn't do anything right now."))
}

pub(super) fn apply_item_effect(app: &mut App, effect: &Effect) {
    match effect {
        Effect::Heal { amount } => {
            let before = app.character.current_hits;
            app.character.heal(*amount);
            let restored = app.character.current_hits - before;
            if restored > 0 {
                app.log.log(format!(
                    "You recover {restored} hits. ({}/{})",
                    app.character.current_hits, app.character.max_hits
                ));
            }
        }
        Effect::Skill { amount, skill } => {
            let Some(run) = app.run.as_mut() else { return };
            // Restores spent points, but never above what the run started with.
            let max = run.max_pools.get(*skill);
            let pool = run.pools.get_mut(*skill);
            let restored = (*amount).min(max - *pool).max(0);
            *pool += restored;
            if restored > 0 {
                app.log.log(format!("Your {skill:?} recovers {restored}. ({}/{max})", *pool));
            }
        }
        Effect::Damage { amount, damage_type } => {
            let Some(enemy) = app.active_enemy.as_mut() else { return };
            let hit = enemy.take_hit(Damage::new(*amount, *damage_type));
            app.log.log(format!(
                "It hits the {} for {} damage! ({}/{} hits left)",
                enemy.name(),
                hit.dealt,
                enemy.current_hits,
                enemy.max_hits()
            ));
            if let Some(line) = affinity_message(enemy.name(), &hit) {
                app.log.log(line);
            }
            if enemy.is_dead() {
                enemy_defeated(app);
            }
        }
        Effect::Cure { status } => {
            let Some(run) = app.run.as_mut() else { return };
            let cured = match status {
                Some(s) => {
                    if run.statuses.remove(*s) { vec![*s] } else { Vec::new() }
                }
                None => run.statuses.clear(),
            };
            for s in cured {
                app.log.system(s.ended_text());
            }
        }
        // Equipment effects do nothing when "used".
        Effect::Defend { .. } | Effect::Capacity { .. } | Effect::Custom { .. } => {}
    }
}

/// If an item is waiting for room in the bag, ask what to drop for it.
pub(super) fn offer_next_swap(app: &mut App) {
    let Some(found) = app.pending_loot.first() else { return };
    let name = found.template().name.clone();
    let summary = found.template().summary();
    let mut items: Vec<String> = app
        .character
        .inventory
        .iter()
        .map(|entry| format!("Drop {}", entry.label()))
        .collect();
    items.push(format!("Leave the {name} behind"));
    let title = if summary.is_empty() {
        format!("Bag full: {name}")
    } else {
        format!("Bag full: {name} ({summary})")
    };
    app.popup = Some(Popup::new(PopupKind::SwapLoot, title, items));
}

/// The player picked an entry in the swap prompt: a bag item to drop, or the last
/// entry, which leaves the found item behind.
pub(super) fn swap_pending_item(app: &mut App, index: usize) {
    if index >= app.character.inventory.len() {
        leave_pending_item(app);
        return;
    }
    let found = app.pending_loot.remove(0);
    let quantity = app.character.inventory.get(index).map_or(1, |e| e.quantity);
    if let Some(dropped) = app.character.inventory.remove(index, quantity) {
        app.log.log(format!(
            "You drop the {} and take the {}.",
            dropped.label(),
            found.template().name
        ));
    }
    if let Err(found) = app.character.inventory.add(found) {
        // Shouldn't happen (a slot was just freed), but never lose the item silently.
        app.pending_loot.insert(0, found);
    }
    offer_next_swap(app);
}

/// Leave the first waiting item behind for good, then ask about the next one.
pub(super) fn leave_pending_item(app: &mut App) {
    if !app.pending_loot.is_empty() {
        let left = app.pending_loot.remove(0);
        app.log.log(format!("You leave the {} behind.", left.template().name));
    }
    offer_next_swap(app);
}