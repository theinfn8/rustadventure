//! Floors, rooms, searching, and how a run starts and ends.

use crate::app::{App, AppLocation, DungeonLocation};
use crate::combat::{Status, POISON_DAMAGE};
use crate::dungeon::{Deck, RoomEvent};
use crate::dungeon::TrapTrigger;
use crate::dungeon::{DungeonRun, RunEnd};
use crate::combat::Enemy;

use super::*;

pub(super) fn end_event(app: &mut App) {
    app.location = AppLocation::Dungeon(DungeonLocation::Exploring);
    app.active_enemy = None;
}

/// The player is moving on from the current room: statuses count down, and poison
/// bites. Returns false if the player didn't survive it.
pub(super) fn leave_room(app: &mut App) -> bool {
    let Some(run) = app.run.as_mut() else { return true };
    let poisoned = run.statuses.has(Status::Poisoned);
    let ended = run.statuses.leave_room();

    if poisoned {
        if app.god_mode {
            app.log.damage(format!("The poison burns ({POISON_DAMAGE} damage), but the gods protect you."));
        } else {
            app.character.take_damage(POISON_DAMAGE);
            app.log.damage(format!("The poison burns in your veins. ({POISON_DAMAGE} damage)"));
            if app.check_death() {
                return false;
            }
        }
    }
    for status in ended {
        app.log.system(status.ended_text());
    }
    true
}

/// Turn the current room's event into hidden treasure, found by searching.
/// Used after any event that can leave loot behind: a defeated mob, a disarmed trap...
pub(super) fn leave_treasure(app: &mut App, code: u32, level: u32) {
    if let Some(room) = app.run.as_mut().and_then(|run| run.deck.current_mut()) {
        room.event = RoomEvent::Treasure { code, level };
    }
}

/// Search the current room. Hidden treasure is rolled and collected; either way the
/// room is left empty, so it can't be searched for loot twice.
pub(super) fn search_room(app: &mut App) {
    if app.run.as_ref().is_some_and(|run| run.statuses.has(Status::Confused)) {
        app.log.log("Your thoughts swim too much to search properly.");
        return;
    }
    let Some(room) = app.run.as_mut().and_then(|run| run.deck.current_mut()) else {
        return;
    };
    if let RoomEvent::Trap(trap) = room.event {
        if trap.trigger == TrapTrigger::OnSearch {
            spring_trap(app, trap);
            app.location = AppLocation::Dungeon(DungeonLocation::Trap);
            return;
        }
    }
    let RoomEvent::Treasure { code, level } = room.event else {
        app.log.log("You search the room but find nothing of use.");
        return;
    };
    room.event = RoomEvent::Empty;

    let town = crate::data::town_data(&app.town.id);
    let loot = match (crate::data::treasure_table(code), town) {
        (Some(table), Some(town)) => table.roll(town, level, &mut rand::rng()),
        _ => Vec::new(),
    };
    if loot.is_empty() {
        app.log.log("You search the room but find nothing of use.");
        return;
    }
    for drop in loot {
        collect_loot(app, drop);
    }
    // Anything that didn't fit gets a swap-or-leave prompt, one item at a time.
    offer_next_swap(app);
}

/// Finish the current run. Leaving or escaping returns to the town square. Death loses
/// all the gold being carried (banked gold is safe), and the player wakes up in the temple.
pub fn end_run(app: &mut App, how: RunEnd) {
    app.gear_view = false;
    let run_xp = app.run.take().map_or(0, |run| run.xp);
    app.active_enemy = None;
    app.active_trap = None;
    // Close anything left open, e.g. the inventory popup mid-fight.
    app.popup = None;
    app.spinner = None;
    app.pending_loot.clear();

    match how {
        RunEnd::Left | RunEnd::Fled => {
            go_to(app, app.town_start());
            bring_back_xp(app, run_xp);
        }
        RunEnd::Died => {
            if run_xp > 0 {
                app.log.damage(format!("The {run_xp} XP you earned on this run is lost."));
            }
            let lost = app.character.gold;
            app.character.gold = 0;
            // TODO: decide whether waking restores all hits, or only some until the player rests.
            app.character.current_hits = app.character.max_hits;

            // Wake up wherever the town says (the temple in Greyhaven).
            app.location = AppLocation::Town(app.town.wake_index());
            app.log.log(app.town.wake_text.clone());
            if lost > 0 {
                app.log.damage(format!("Your coin purse is gone. {lost} gold lost."));
            }
        }
    }
    // Whatever happened, the result is kept.
    autosave(app);
}

/// Add a run's XP to the character, up to the next level's threshold.
fn bring_back_xp(app: &mut App, xp: u32) {
    if xp == 0 {
        return;
    }
    let (kept, lost) = app.character.bank_xp(xp);
    let c = &app.character;
    app.log.loot(format!("You bring back {kept} XP. ({}/{})", c.xp, c.xp_needed()));
    if lost > 0 {
        app.log.warn(format!(
            "{lost} XP went to waste. Raise your level at the Guild before your next run."
        ));
    } else if c.can_level() {
        app.log.system(format!("The Guild can raise you to level {}.", c.level + 1));
    }
}

/// Generate a new deck for `floor` and show its first room.
/// Starts a new run if there isn't one; otherwise the run continues onto the new floor.
pub(super) fn start_floor(app: &mut App, floor: u32) {
    let Some(town) = crate::data::town_data(&app.town.id) else { return };
    match Deck::generate(town, floor, &mut rand::rng()) {
        Ok(deck) => {
            let shown = app.town.dungeon.display_floor(floor);
            app.log.log(format!("Floor {shown}: {}", deck.theme.name));
            match app.run.as_mut() {
                Some(run) => run.next_floor(deck),
                None => app.run = Some(DungeonRun::new(deck, app.character.total_skills())),
            }
            enter_room(app);
        }
        Err(e) => {
            app.log.log(format!("The way down is blocked. ({e})"));
            app.location = AppLocation::Dungeon(DungeonLocation::Entrance);
        }
    }
}

/// Describe the current room and start its event. With no rooms left, show the stairs.
pub(super) fn enter_room(app: &mut App) {
    let Some(deck) = app.run.as_ref().map(|run| &run.deck) else {
        app.location = AppLocation::Dungeon(DungeonLocation::Entrance);
        return;
    };

    let Some(room) = deck.current().copied() else {
        // Floor cleared: the stairs appear, and the next floor becomes available.
        let floor = deck.floor;
        app.log.log(deck.stairs_description().to_string());
        app.character.unlock_floor(&app.town.id, floor + 1);
        app.location = AppLocation::Dungeon(DungeonLocation::Stairs);
        return;
    };

    app.log.log(room.description.to_string());
    if let Some(highlight) = room.highlight {
        app.log.log(highlight.to_string());
    }

    let dungeon = |loc| AppLocation::Dungeon(loc);
    app.location = match room.event {
        RoomEvent::Empty => dungeon(DungeonLocation::Exploring),
        RoomEvent::Monster(mob) => {
            app.active_enemy = Some(Enemy::new(mob));
            app.log.log(format!("A {} appears!", mob.name));
            dungeon(DungeonLocation::Monster)
        }
        RoomEvent::Trap(trap) => match trap.trigger {
            TrapTrigger::OnEnter => {
                spring_trap(app, trap);
                dungeon(DungeonLocation::Trap)
            }
            // Hidden until the room is searched.
            TrapTrigger::OnSearch => dungeon(DungeonLocation::Exploring),
        },
        // Hidden: looks like any quiet room until searched.
        RoomEvent::Treasure { .. } => dungeon(DungeonLocation::Exploring),
        RoomEvent::BossDoor(_) => dungeon(DungeonLocation::BossDoor),
        RoomEvent::Boss(boss) => {
            app.active_enemy = Some(Enemy::new(&boss.mob));
            app.log.log(format!("The {} rises to face you!", boss.mob.name));
            dungeon(DungeonLocation::Monster)
        }
    };
}