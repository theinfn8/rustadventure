use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind};

use crate::app::{App, AppLocation, DungeonLocation};
use crate::town::{BankService, Town, TownAction};
use crate::character::{GearChange, Slot, Source};
use crate::combat::{Affinity, Damage, Hit, Status, POISON_DAMAGE};
use crate::item::{Effect, EquipLocation, Item, ItemCategory};
use crate::deck::{Deck, RoomEvent};
use crate::trap::{halved, ActiveTrap, CounterResult, Trap, TrapTrigger};
use crate::dungeon_run::{DungeonRun, RunEnd};
use crate::enemy::Enemy;
use crate::inventory::InventoryItem;
use crate::treasure::Loot;
use rand::Rng;
use crate::popup::{Popup, PopupKind, Spinner};


#[derive(Debug, Clone, Copy)]
pub enum Action {
    GoTo(AppLocation),
    /// Back to the current town's starting location.
    GoToTownStart,
    /// Go to another town, by id.
    Travel(&'static str),
    /// Flavor text only (placeholder for shops, rumours, etc.).
    Message(&'static str),
    Quit,
    Attack,
    Flee,
    Search,
    /// Toggle god mode (testing aid).
    Pray,
    /// Open one of the bank's popups.
    OpenBank(PopupKind),
    /// Use counter number N of the sprung trap.
    TrapCounter(usize),
    EnterFloor,
    NextRoom,
    Descend,
    EnterBossRoom,
    LeaveDungeon,
    OpenInventory,
    /// Show or hide the gear overview.
    ToggleGearView,
    PopupUp,
    PopupDown,
    PopupSelect,
    PopupClose,
    SpinnerStep(i64),
    SpinnerMin,
    SpinnerMax,
    SpinnerConfirm,
    SpinnerClose,
}

#[derive(Debug, Clone)]
pub struct Choice {
    pub key: KeyCode,
    pub label: &'static str,
    pub action: Action,
}

const fn choice(key: char, label: &'static str, action: Action) -> Choice {
    Choice { key: KeyCode::Char(key), label, action }
}

const fn choice_key(key: KeyCode, label: &'static str, action: Action) -> Choice {
    Choice { key, label, action }
}

const GLOBAL: &[Choice] = &[
    choice('i', "", Action::OpenInventory),
    choice('v', "", Action::ToggleGearView),
];

/// Keys that work everywhere, so town data may not use them.
pub const GLOBAL_KEYS: &[char] = &['i', 'v'];
const ENTER_DUNGEON: Action = Action::GoTo(AppLocation::Dungeon(DungeonLocation::Entrance));

const DUNGEON_ENTRANCE: &[Choice] = &[
    choice('e', "(E)nter", Action::EnterFloor),
    choice('l', "(L)eave", Action::GoToTownStart),
    choice('q', "(Q)uit", Action::Quit),
];

/// A quiet room: nothing attacking. It may hide treasure, so searching is worth a try.
const DUNGEON_EXPLORE: &[Choice] = &[
    choice('s', "(S)earch", Action::Search),
    choice('x', "E(x)plore", Action::NextRoom),
    choice('l', "(L)eave Dungeon", Action::LeaveDungeon),
];

const DUNGEON_BOSS_DOOR: &[Choice] = &[
    choice('e', "(E)nter", Action::EnterBossRoom),
    choice('r', "(R)etreat", Action::LeaveDungeon),
];

const DUNGEON_STAIRS: &[Choice] = &[
    choice('d', "(D)escend", Action::Descend),
    choice('l', "(L)eave Dungeon", Action::LeaveDungeon),
];

const DUNGEON_MONSTER: &[Choice] = &[
    choice('a', "(A)ttack", Action::Attack),
    choice('r', "(R)un", Action::Flee),
];

const POPUP: &[Choice] = &[
    choice_key(KeyCode::Up, "↑↓ Select", Action::PopupUp),
    choice_key(KeyCode::Down, "", Action::PopupDown),
    choice_key(KeyCode::Enter, "Enter Choose", Action::PopupSelect),
    choice_key(KeyCode::Esc, "Esc Close", Action::PopupClose),
    // Check your gear without closing the popup (e.g. while deciding what to swap).
    choice('v', "(V)iew gear", Action::ToggleGearView),
];

/// Keys while the gear overview is open: just ways to close it.
const GEAR_VIEW: &[Choice] = &[
    choice_key(KeyCode::Esc, "Esc Close", Action::ToggleGearView),
    choice('v', "", Action::ToggleGearView),
];

/// Keys while the number spinner is open.
const SPINNER: &[Choice] = &[
    choice_key(KeyCode::Up, "↑↓ ±1", Action::SpinnerStep(1)),
    choice_key(KeyCode::Down, "", Action::SpinnerStep(-1)),
    choice_key(KeyCode::PageUp, "PgUp/PgDn ±10", Action::SpinnerStep(10)),
    choice_key(KeyCode::PageDown, "", Action::SpinnerStep(-10)),
    choice_key(KeyCode::Home, "", Action::SpinnerMin),
    choice_key(KeyCode::End, "", Action::SpinnerMax),
    choice_key(KeyCode::Enter, "Enter OK", Action::SpinnerConfirm),
    choice_key(KeyCode::Esc, "Esc Cancel", Action::SpinnerClose),
];

pub fn choices(app: &App) -> &'static [Choice] {
    // The gear overview sits on top of everything, so it takes the keys first.
    if app.gear_view {
        return GEAR_VIEW;
    }
    if app.spinner.is_some() {
        return SPINNER;
    }
    if app.popup.is_some() {
        return POPUP;
    }

    match app.location {
        AppLocation::Town(index) => crate::data::town_menu(&app.town.id, index),
        AppLocation::Dungeon(dungeon) => match dungeon {
            DungeonLocation::Monster => DUNGEON_MONSTER,
            DungeonLocation::Trap => match &app.active_trap {
                Some(active) => crate::data::trap_menu(&active.trap.id),
                None => &[],
            },
            DungeonLocation::Exploring => DUNGEON_EXPLORE,
            DungeonLocation::Entrance => DUNGEON_ENTRANCE,
            DungeonLocation::BossDoor => DUNGEON_BOSS_DOOR,
            DungeonLocation::Stairs => DUNGEON_STAIRS,
        },
    }
}

fn extra_choices(app: &App) -> &'static [Choice] {
    if app.popup.is_some() || app.spinner.is_some() || app.gear_view { &[] } else { GLOBAL }
}

pub fn hint_text(app: &App) -> String {
    choices(app)
        .iter()
        .chain(extra_choices(app))
        .map(|c| c.label)
        .filter(|label| !label.is_empty())
        .collect::<Vec<_>>()
        .join("|")
}


pub fn handle_key(app: &mut App, key: KeyEvent) {
    if key.kind != KeyEventKind::Press {
        return;
    }

    let code = match key.code {
        KeyCode::Char(c) => KeyCode::Char(c.to_ascii_lowercase()),
        other => other,
    };

    let found = choices(app)
        .iter()
        .chain(extra_choices(app))
        .find(|ch| ch.key == code);

    if let Some(choice) = found {
        apply(app, choice.action);
    }

}

fn apply(app: &mut App, action: Action) {
    match action {
        Action::GoTo(to) => go_to(app, to),
        Action::GoToTownStart => go_to(app, app.town_start()),
        Action::Travel(town_id) => travel(app, town_id),
        Action::Message(text) => app.log.log(text.to_string()),
        Action::Quit => app.running = false,
        // TODO: let the player pick any unlocked floor (the floor warp).
        Action::EnterFloor => start_floor(app, app.town.dungeon.first_floor),
        Action::NextRoom => {
            if !leave_room(app) {
                return; // didn't survive the walk
            }
            if let Some(run) = app.run.as_mut() {
                run.deck.clear_room();
            }
            enter_room(app);
        }
        Action::Descend => {
            if !leave_room(app) {
                return;
            }
            let next = app.run.as_ref().map_or(1, |run| run.floor() + 1);
            app.log.log("You descend the stairs...");
            start_floor(app, next);
        }
        Action::EnterBossRoom => {
            if !leave_room(app) {
                return;
            }
            if let Some(run) = app.run.as_mut() {
                run.deck.clear_room(); // the door
            }
            enter_room(app);
        }
        Action::LeaveDungeon => {
            app.log.log("You make your way back to the surface.");
            end_run(app, RunEnd::Left);
        }
        Action::Attack => attack(app),
        Action::Flee => {
            // Running ends the run: there's no slipping past a monster to the next room.
            app.log.log("You flee back toward the surface!");
            end_run(app, RunEnd::Fled);
        }
        Action::Search => search_room(app),
        Action::Pray => {
            app.god_mode = !app.god_mode;
            let text = if app.god_mode {
                "The gods smile down upon you."
            } else {
                "The gods giveth, and the gods taketh away..."
            };
            app.log.system(text);
        }
        Action::OpenBank(kind) => open_bank_popup(app, kind),
        Action::SpinnerStep(delta) => {
            if let Some(spinner) = app.spinner.as_mut() {
                spinner.step(delta);
            }
        }
        Action::SpinnerMin => {
            if let Some(spinner) = app.spinner.as_mut() {
                spinner.to_min();
            }
        }
        Action::SpinnerMax => {
            if let Some(spinner) = app.spinner.as_mut() {
                spinner.to_max();
            }
        }
        Action::SpinnerConfirm => {
            if let Some(spinner) = app.spinner.take() {
                on_spinner_confirm(app, spinner.kind, spinner.value());
            }
        }
        Action::SpinnerClose => {
            // Cancelling an item amount goes back to the item list; gold just closes.
            match app.spinner.take().map(|spinner| spinner.kind) {
                Some(PopupKind::StoreAmount(_)) => open_bank_popup(app, PopupKind::StoreItem),
                Some(PopupKind::RetrieveAmount(_)) => open_bank_popup(app, PopupKind::RetrieveItem),
                _ => {}
            }
        }
        Action::TrapCounter(index) => use_trap_counter(app, index),
        Action::OpenInventory => open_inventory(app),
        Action::ToggleGearView => app.gear_view = !app.gear_view,
        Action::PopupUp => {
            if let Some(popup) = app.popup.as_mut() {
                popup.previous();
            }
        }
        Action::PopupDown => {
            if let Some(popup) = app.popup.as_mut() {
                popup.next();
            }
        }
        Action::PopupSelect => {
            if let Some(popup) = app.popup.take() {
                on_popup_select(app, popup.kind, popup.selected());
            }
        }
        Action::PopupClose => {
            // Closing the swap prompt means "leave it behind".
            if let Some(popup) = app.popup.take() {
                if popup.kind == PopupKind::SwapLoot {
                    leave_pending_item(app);
                }
            }
        }
    }
}

fn go_to(app: &mut App, to: AppLocation) {
    let from = app.location;
    let start = app.town_start();
    let text = if to == start && from != start {
        format!(
            "You leave the {} and head back to the {}.",
            app.location_name(from),
            app.location_name(to)
        )
    } else {
        format!("You enter the {}.", app.location_name(to))
    };
    app.log.log(text);
    if let Some(desc) = app.location_description(to) {
        app.log.log(desc.to_string());
    }
    if to == AppLocation::Dungeon(DungeonLocation::Entrance) {
        warn_if_underleveled(app);
    }
    app.location = to;
    app.active_enemy = None;

    // Leaving the dungeon by any route ends the run; the next visit starts fresh.
    if !matches!(to, AppLocation::Dungeon(_)) {
        app.run = None;
    }
}
 
/// The entrance warns characters below the dungeon's recommended level. It never blocks.
fn warn_if_underleveled(app: &mut App) {
    let dungeon = &app.town.dungeon;
    if app.character.level >= dungeon.recommended_level {
        return;
    }
    let text = match &dungeon.warning {
        Some(text) => text.clone(),
        None => format!(
            "A cold dread settles over you. This place is dangerous for adventurers below level {}.",
            dungeon.recommended_level
        ),
    };
    app.log.warn(text);
}

/// Go to another town and arrive at its starting location.
fn travel(app: &mut App, town_id: &str) {
    let Some(town) = crate::data::town(town_id) else { return };
    app.town = town;
    app.location = town.start_index_location();
    app.log.log(format!("You travel to {}.", town.name));
    if let Some(desc) = app.location_description(app.location) {
        app.log.log(desc.to_string());
    }
}

fn end_event(app: &mut App) {
    app.location = AppLocation::Dungeon(DungeonLocation::Exploring);
    app.active_enemy = None;
}


fn attack(app: &mut App) {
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
fn enemy_defeated(app: &mut App) {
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
    // Whatever it carried is left in the room, waiting to be searched for.
    leave_treasure(app, template.treasure_code, template.level);
    end_event(app);
}

/// The player is moving on from the current room: statuses count down, and poison
/// bites. Returns false if the player didn't survive it.
fn leave_room(app: &mut App) -> bool {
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
fn leave_treasure(app: &mut App, code: u32, level: u32) {
    if let Some(room) = app.run.as_mut().and_then(|run| run.deck.current_mut()) {
        room.event = RoomEvent::Treasure { code, level };
    }
}

/// Search the current room. Hidden treasure is rolled and collected; either way the
/// room is left empty, so it can't be searched for loot twice.
fn search_room(app: &mut App) {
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

/// Gold goes into the character's purse and items into the bag. Carried gold is lost on death.
fn collect_loot(app: &mut App, loot: Loot) {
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

/// A combat log line explaining an affinity, or None for a normal hit.
fn affinity_message(name: &str, hit: &Hit) -> Option<String> {
    let kind = hit.damage.damage_type.to_string().to_lowercase();
    match hit.affinity? {
        Affinity::Immune => Some(format!("The {name} is unaffected by the {kind} damage!")),
        Affinity::Resistant => Some(format!("The {name} resists the {kind} damage.")),
        Affinity::Weak => Some(format!("The {kind} damage strikes a weak spot!")),
    }
}

// ---- Traps ----

/// A trap springs: warn the player and start its countdown.
fn spring_trap(app: &mut App, trap: &'static Trap) {
    app.log.warn(&trap.trigger_text);
    app.active_trap = Some(ActiveTrap::new(trap));
}

/// The player paid for one of the trap's counters.
fn use_trap_counter(app: &mut App, index: usize) {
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
                crate::trap::TrapKind::Mechanical => "disarm",
                crate::trap::TrapKind::Magic => "dispel",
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
fn resolve_trap(app: &mut App, disarmed: bool) {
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

// ---- Town menus from data ----

/// Turn a town's JSON choices into menus, one per location (same order as
/// `town.locations`). Called once at load; references point into the loaded data.
pub fn build_town_menu(town: &'static Town) -> Vec<Vec<Choice>> {
    town.locations
        .iter()
        .map(|spot| {
            spot.choices
                .iter()
                .map(|c| Choice {
                    key: KeyCode::Char(c.key.to_ascii_lowercase()),
                    label: &c.label,
                    action: town_action(town, &c.action),
                })
                .collect()
        })
        .collect()
}

/// What a town action does in the game.
fn town_action(town: &Town, action: &'static TownAction) -> Action {
    match action {
        TownAction::GoTo { location } => {
            let index = town.index_of(location).expect("checked by validate_town");
            Action::GoTo(AppLocation::Town(index))
        }
        TownAction::Message { text } => Action::Message(text),
        TownAction::EnterDungeon => ENTER_DUNGEON,
        TownAction::Bank { service } => Action::OpenBank(match service {
            BankService::DepositGold => PopupKind::DepositGold,
            BankService::WithdrawGold => PopupKind::WithdrawGold,
            BankService::StoreItem => PopupKind::StoreItem,
            BankService::RetrieveItem => PopupKind::RetrieveItem,
            BankService::EquipGear => PopupKind::EquipGear,
            BankService::UnequipGear => PopupKind::UnequipGear,
        }),
        TownAction::Pray => Action::Pray,
        TownAction::Travel { town } => Action::Travel(town),
        TownAction::Quit => Action::Quit,
    }
}

// ---- Using items ----

/// The player picked an item in the inventory popup. Consumables are used;
/// anything else just shows its description.
fn use_item(app: &mut App, index: usize) {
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
fn why_not_useful(app: &App, item: &Item) -> Option<&'static str> {
    let run = app.run.as_ref();
    let mut reason = None;
    for effect in &item.effects {
        let useful = match effect {
            Effect::Heal { .. } => {
                reason.get_or_insert("You're already at full health.");
                app.character.current_hits < app.character.max_hits
            }
            Effect::Skill { .. } => {
                reason.get_or_insert("That will only help you in the dungeon.");
                run.is_some()
            }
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

fn apply_item_effect(app: &mut App, effect: &Effect) {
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
            if let Some(run) = app.run.as_mut() {
                // Can go above the run's starting value: that's what tonics are for.
                *run.pools.get_mut(*skill) += amount;
                app.log.log(format!("Your {skill:?} rises by {amount} for this run."));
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

// ---- Bank ----

/// The player confirmed an amount in the spinner.
fn on_spinner_confirm(app: &mut App, kind: PopupKind, amount: u32) {
    let c = &mut app.character;
    match kind {
        PopupKind::DepositGold => {
            let moved = c.deposit_gold(amount);
            app.log.system(format!("You deposit {moved} gold. The bank holds {} gold.", c.bank_gold));
        }
        PopupKind::WithdrawGold => {
            let moved = c.withdraw_gold(amount);
            app.log.system(format!("You withdraw {moved} gold. The bank holds {} gold.", c.bank_gold));
        }
        PopupKind::StoreAmount(index) => {
            move_to_bank(app, index, amount);
            reopen_if_not_empty(app, PopupKind::StoreItem);
        }
        PopupKind::RetrieveAmount(index) => {
            move_to_bag(app, index, amount);
            reopen_if_not_empty(app, PopupKind::RetrieveItem);
        }
        _ => {}
    }
}

/// Open the bank popup for depositing/withdrawing gold or storing/retrieving items.
/// Shows a message instead when there's nothing to move.
fn open_bank_popup(app: &mut App, kind: PopupKind) {
    let c = &app.character;
    match kind {
        // Gold uses the number spinner, starting at the full amount.
        PopupKind::DepositGold => match c.gold {
            0 => app.log.system("You have no gold to deposit."),
            gold => {
                app.spinner = Some(Spinner::new(kind, "Deposit gold", "gold", 1, gold, gold));
            }
        },
        PopupKind::WithdrawGold => match c.bank_gold {
            0 => app.log.system("The bank holds none of your gold."),
            banked => {
                app.spinner = Some(Spinner::new(kind, "Withdraw gold", "gold", 1, banked, banked));
            }
        },
        PopupKind::StoreItem => {
            if c.inventory.is_empty() {
                app.log.system("Your bag is empty.");
            } else {
                let title = format!("Store an item ({}/{} in bag)", c.inventory.len(), c.inventory_slots());
                let items = c.inventory.iter().map(|e| e.label()).collect();
                app.popup = Some(Popup::new(kind, title, items));
            }
        }
        PopupKind::EquipGear => {
            let gear = equippable(app);
            if gear.is_empty() {
                app.log.system("You have no gear to put on, in your bag or at the bank.");
            } else {
                let items = gear.iter().map(|&(from, i)| gear_label(app, from, i)).collect();
                app.popup = Some(Popup::new(kind, "Put on gear", items));
            }
        }
        PopupKind::UnequipGear => {
            let worn = worn_slots(app);
            if worn.is_empty() {
                app.log.system("You aren't wearing anything to take off.");
            } else {
                let items = worn
                    .iter()
                    .filter_map(|&slot| {
                        let entry = app.character.gear.get(slot).as_ref()?;
                        Some(format!("{}: {}", slot.name(), entry.label()))
                    })
                    .collect();
                app.popup = Some(Popup::new(kind, "Take off gear", items));
            }
        }
        PopupKind::RetrieveItem => {
            if c.bank.is_empty() {
                app.log.system("You have nothing stored at the bank.");
            } else {
                let title = format!("Retrieve an item ({}/{} in bag)", c.inventory.len(), c.inventory_slots());
                let items = c.bank.iter().map(|e| e.label()).collect();
                app.popup = Some(Popup::new(kind, title, items));
            }
        }
        _ => {}
    }
}

/// After moving an item, show the list again so several can be moved in a row (Esc to stop).
fn reopen_if_not_empty(app: &mut App, kind: PopupKind) {
    let has_items = match kind {
        PopupKind::StoreItem => !app.character.inventory.is_empty(),
        PopupKind::RetrieveItem => !app.character.bank.is_empty(),
        _ => false,
    };
    if has_items {
        open_bank_popup(app, kind);
    }
}

/// The player picked a bag entry to store. A stack asks how many first;
/// a single item moves straight away.
fn store_item(app: &mut App, index: usize) {
    let Some(entry) = app.character.inventory.get(index) else { return };
    if entry.quantity > 1 {
        let title = format!("Store {}", entry.template().name);
        let suffix = format!("of {}", entry.quantity);
        let max = entry.quantity;
        app.spinner = Some(Spinner::new(PopupKind::StoreAmount(index), title, suffix, 1, max, max));
    } else {
        move_to_bank(app, index, 1);
        reopen_if_not_empty(app, PopupKind::StoreItem);
    }
}

/// The player picked a stored entry to take back. A stack asks how many first.
fn retrieve_item(app: &mut App, index: usize) {
    let Some(entry) = app.character.bank.get(index) else { return };
    if entry.quantity > 1 {
        let title = format!("Retrieve {}", entry.template().name);
        let suffix = format!("of {}", entry.quantity);
        let max = entry.quantity;
        app.spinner = Some(Spinner::new(PopupKind::RetrieveAmount(index), title, suffix, 1, max, max));
    } else {
        move_to_bag(app, index, 1);
        reopen_if_not_empty(app, PopupKind::RetrieveItem);
    }
}

/// Move `quantity` from the bag entry at `index` to the bank (splitting a stack if needed).
fn move_to_bank(app: &mut App, index: usize, quantity: u32) {
    let c = &mut app.character;
    let Some(entry) = c.inventory.remove(index, quantity) else { return };
    let label = entry.label();
    // The bank is unlimited, so this always succeeds.
    if c.bank.add(entry).is_ok() {
        app.log.log(format!("You store the {label}."));
    }
}

/// Move `quantity` from the bank entry at `index` into the bag, if there's room.
fn move_to_bag(app: &mut App, index: usize, quantity: u32) {
    let c = &mut app.character;
    let Some(entry) = c.bank.remove(index, quantity) else { return };
    let label = entry.label();
    match c.inventory.add(entry) {
        Ok(()) => app.log.log(format!("You take the {label} from the bank.")),
        Err(entry) => {
            // No room: put it back. It rejoins its stack in the bank.
            let _ = c.bank.add(entry);
            app.log.system(format!("Your bag is full. The {label} stays in the bank."));
        }
    }
}

// ---- Gear (at the bank) ----

/// Every equippable item in the bag and the bank, in the order the popup lists them.
fn equippable(app: &App) -> Vec<(Source, usize)> {
    let c = &app.character;
    let from_bag = c.inventory.iter().enumerate().map(|(i, e)| (Source::Bag, i, e));
    let from_bank = c.bank.iter().enumerate().map(|(i, e)| (Source::Bank, i, e));
    from_bag
        .chain(from_bank)
        .filter(|(_, _, entry)| entry.template().equip_to.is_some())
        .map(|(from, i, _)| (from, i))
        .collect()
}

/// "[Bag] Leather Cap (head)", for the equip list.
fn gear_label(app: &App, from: Source, index: usize) -> String {
    let c = &app.character;
    let entry = match from {
        Source::Bag => c.inventory.get(index),
        Source::Bank => c.bank.get(index),
    };
    let Some(entry) = entry else { return String::new() };
    let place = match from {
        Source::Bag => "Bag",
        Source::Bank => "Bank",
    };
    let kind = match entry.template().equip_to {
        Some(EquipLocation::Weapon) => "one-handed",
        Some(EquipLocation::Weapon2h) => "two-handed",
        Some(EquipLocation::Head) => "head",
        Some(EquipLocation::Chest) => "chest",
        Some(EquipLocation::Gloves) => "gloves",
        Some(EquipLocation::Legs) => "legs",
        Some(EquipLocation::Feet) => "feet",
        Some(EquipLocation::Neck) => "neck",
        Some(EquipLocation::Finger) => "ring",
        Some(EquipLocation::Bag) => "bag",
        None => "",
    };
    format!("[{place}] {} ({kind})", entry.label())
}

/// Slots that currently hold something, in display order.
fn worn_slots(app: &App) -> Vec<Slot> {
    Slot::ALL.into_iter().filter(|&slot| app.character.gear.get(slot).is_some()).collect()
}

/// The player picked an item from the equip list.
fn equip_gear(app: &mut App, index: usize) {
    let Some(&(from, i)) = equippable(app).get(index) else { return };
    let name = match from {
        Source::Bag => app.character.inventory.get(i),
        Source::Bank => app.character.bank.get(i),
    }
    .map(|e| e.template().name.clone())
    .unwrap_or_default();

    match app.character.equip(from, i, None) {
        Ok(change) => {
            app.log.log(format!("You put on the {name}."));
            report_gear_change(app, &change);
            // More to put on? Show the list again (Esc to stop).
            if !equippable(app).is_empty() {
                open_bank_popup(app, PopupKind::EquipGear);
            }
        }
        Err(e) => app.log.system(format!("You can't put that on ({e:?}).")),
    }
}

/// The player picked a worn item to take off. It goes into the bank.
fn unequip_gear(app: &mut App, index: usize) {
    let Some(&slot) = worn_slots(app).get(index) else { return };
    if let Some(change) = app.character.unequip(slot) {
        report_gear_change(app, &change);
        if !worn_slots(app).is_empty() {
            open_bank_popup(app, PopupKind::UnequipGear);
        }
    }
}

/// Say what came off and what had to move because the bag got smaller.
fn report_gear_change(app: &mut App, change: &GearChange) {
    for item in &change.removed {
        app.log.system(format!("You take off the {} and store it in the bank.", item.label()));
    }
    for item in &change.overflow {
        app.log.system(format!("Your bag is smaller now. The {} goes into the bank.", item.label()));
    }
}

// ---- Full bag: swap or leave ----

/// If an item is waiting for room in the bag, ask what to drop for it.
fn offer_next_swap(app: &mut App) {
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
fn swap_pending_item(app: &mut App, index: usize) {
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
fn leave_pending_item(app: &mut App) {
    if !app.pending_loot.is_empty() {
        let left = app.pending_loot.remove(0);
        app.log.log(format!("You leave the {} behind.", left.template().name));
    }
    offer_next_swap(app);
}

// ---- Dungeon floors ----


/// Finish the current run. Leaving or escaping returns to the town square. Death loses
/// all the gold being carried (banked gold is safe), and the player wakes up in the temple.
pub fn end_run(app: &mut App, how: RunEnd) {
    app.gear_view = false;
    app.run = None;
    app.active_enemy = None;
    app.active_trap = None;
    // Close anything left open, e.g. the inventory popup mid-fight.
    app.popup = None;
    app.spinner = None;
    app.pending_loot.clear();

    match how {
        RunEnd::Left | RunEnd::Fled => go_to(app, app.town_start()),
        RunEnd::Died => {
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
}

/// Generate a new deck for `floor` and show its first room.
/// Starts a new run if there isn't one; otherwise the run continues onto the new floor.
fn start_floor(app: &mut App, floor: u32) {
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
fn enter_room(app: &mut App) {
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

fn open_inventory(app: &mut App) {
    let items = app.character.inventory.iter().map(|e| e.label()).collect();
    app.popup = Some(Popup::new(PopupKind::Inventory, "Inventory", items));
}

/// The player picked entry `index` from a popup (None if the list was empty).
fn on_popup_select(app: &mut App, kind: PopupKind, index: Option<usize>) {
    let Some(index) = index else { return };
    match kind {
        PopupKind::Inventory => use_item(app, index),
        PopupKind::SwapLoot => swap_pending_item(app, index),
        PopupKind::EquipGear => equip_gear(app, index),
        PopupKind::UnequipGear => unequip_gear(app, index),
        PopupKind::StoreItem => store_item(app, index),
        PopupKind::RetrieveItem => retrieve_item(app, index),
        // Gold amounts use the spinner, not a list (see on_spinner_confirm).
        PopupKind::DepositGold
        | PopupKind::WithdrawGold
        | PopupKind::StoreAmount(_)
        | PopupKind::RetrieveAmount(_) => {}
        PopupKind::Attacks | PopupKind::Defenses => {
            // TODO: assign or use the chosen ability once abilities exist.
        }
    }
}