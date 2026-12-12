//! Traps: springing, counters, and going off.

use ratatui::crossterm::event::KeyCode;
use crate::app::{App, AppLocation, DungeonLocation};
use crate::dungeon::RoomEvent;
use crate::dungeon::{halved, ActiveTrap, CounterResult, Trap};
use rand::Rng;

use super::*;

/// A trap springs: warn the player and start its countdown.
pub(super) fn spring_trap(app: &mut App, trap: &'static Trap) {
    app.log.warn(&trap.trigger_text);
    app.active_trap = Some(ActiveTrap::new(trap));
}

/// The player paid for one of the trap's counters.
pub(super) fn use_trap_counter(app: &mut App, index: usize) {
    let Some(active) = app.active_trap else { return };
    let trap = active.trap;
    let Some(counter) = trap.counters.get(index) else { return };

    let paid = app.run.as_mut().is_some_and(|run| run.spend(counter.skill, counter.cost));
    if !paid {
        app.log.system(format!("You don't have enough {:?} left (needs {}).", counter.skill, counter.cost));
        return;
    }

    match counter.result {
        CounterResult::Disarm => {
            let verb = match trap.kind {
                crate::dungeon::TrapKind::Mechanical => "disarm",
                crate::dungeon::TrapKind::Magic => "dispel",
            };
            app.log.log(format!("You {verb} the {}.", trap.name));
            resolve_trap(app, true);
        }
        CounterResult::Brace => {
            app.log.log(format!("You brace yourself as the {} goes off.", trap.name));
            app.apply_impacts(&halved(&trap.effects));
            resolve_trap(app, false);
        }
        CounterResult::Dodge => {
            app.log.log(format!("You throw yourself clear of the {}.", trap.name));
            resolve_trap(app, false);
        }
    }
}

/// The countdown ran out: the trap goes off at full strength.
pub fn trap_goes_off(app: &mut App) {
    let Some(active) = app.active_trap else { return };
    app.log.damage(format!("The {} goes off!", active.trap.name));
    app.apply_impacts(&active.trap.effects);
    resolve_trap(app, false);
}

/// The trap is done. A disarmed trap may leave behind what it was guarding,
/// hidden until searched; otherwise the room is simply empty.
pub(super) fn resolve_trap(app: &mut App, disarmed: bool) {
    let Some(active) = app.active_trap.take() else { return };
    if app.run.is_none() {
        return; // the trap killed the player
    }
    let trap = active.trap;
    let guarded = trap.treasure.as_ref().filter(|t| rand::rng().random_range(0..100) < t.chance);
    match (disarmed, guarded) {
        (true, Some(t)) => leave_treasure(app, t.code, trap.level),
        _ => {
            if let Some(room) = app.run.as_mut().and_then(|run| run.deck.current_mut()) {
                room.event = RoomEvent::Empty;
            }
        }
    }
    app.location = AppLocation::Dungeon(DungeonLocation::Exploring);
}

/// Each trap's counters as a menu, built once at load.
pub fn build_trap_menu(trap: &'static Trap) -> Vec<Choice> {
    trap.counters
        .iter()
        .enumerate()
        .map(|(i, counter)| Choice {
            key: KeyCode::Char(counter.key()),
            // Built once per trap at startup, so leaking the label to get a 'static str is fine.
            label: Box::leak(counter.label(trap.kind).into_boxed_str()),
            action: Action::TrapCounter(i),
        })
        .collect()
}