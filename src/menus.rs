use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind};

use crate::app::{App, AppLocation, TownLocation, DungeonLocation};
use crate::combat::{Affinity, Hit};
use crate::deck::{Deck, RoomEvent};
use crate::dungeon_run::{DungeonRun, RunEnd};
use crate::enemy::Enemy;
use crate::inventory::InventoryItem;
use crate::treasure::Loot;
use crate::popup::{Popup, PopupKind, Spinner};


#[derive(Debug, Clone, Copy)]
pub enum Action {
    GoTo(AppLocation),
    /// Flavor text only (placeholder for shops, rumours, etc.).
    Message(&'static str),
    Quit,
    Attack,
    Flee,
    Search,
    /// Open one of the bank's popups.
    OpenBank(PopupKind),
    DisarmTrap,
    EscapeTrap,
    EnterFloor,
    NextRoom,
    Descend,
    EnterBossRoom,
    LeaveDungeon,
    OpenInventory,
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

const fn go_town(loc: TownLocation) -> Action {
    Action::GoTo(AppLocation::Town(loc))
}

const GLOBAL: &[Choice] = &[choice('i', "", Action::OpenInventory)];
const BACK_TO_SQUARE: Action = go_town(TownLocation::TownSquare);
const ENTER_DUNGEON: Action = Action::GoTo(AppLocation::Dungeon(DungeonLocation::Entrance));

const TOWN_SQUARE: &[Choice] = &[
    choice('g', "(G)uild", go_town(TownLocation::Guild)),
    choice('b', "(B)ank", go_town(TownLocation::Bank)),
    choice('s', "(S)mith", go_town(TownLocation::Blacksmith)),
    choice('a', "(A)rcanist", go_town(TownLocation::Arcanist)),
    choice('t', "(T)rainer", go_town(TownLocation::Trainer)),
    choice('p', "Tem(p)le", go_town(TownLocation::Temple)),
    choice('d', "(D)ungeon", ENTER_DUNGEON),
    choice('q', "(Q)uit", Action::Quit),
];

const BANK: &[Choice] = &[
    choice('d', "(D)eposit Gold", Action::OpenBank(PopupKind::DepositGold)),
    choice('w', "(W)ithdraw Gold", Action::OpenBank(PopupKind::WithdrawGold)),
    choice('s', "(S)tore Item", Action::OpenBank(PopupKind::StoreItem)),
    choice('r', "(R)etrieve Item", Action::OpenBank(PopupKind::RetrieveItem)),
    choice('e', "(E)xit", BACK_TO_SQUARE),
];

const TEMPLE: &[Choice] = &[
    choice('p', "(P)ray", Action::Message("You kneel and offer a quiet prayer.")),
    choice('e', "(E)xit", BACK_TO_SQUARE),
];

const GUILD: &[Choice] = &[
    choice('r', "(R)umours", Action::Message("You listen in to the local rumours.")),
    choice('m', "(M)essageboard", Action::Message("You read the messages on the messageboard.")),
    choice('s', "(S)leep", Action::Message("You head to your room for the night.")),
    choice('e', "(E)xit", BACK_TO_SQUARE),
];

const BLACKSMITH: &[Choice] = &[
    choice('b', "(B)uy", Action::Message("You buy some equipment from the blacksmith.")),
    choice('s', "(S)ell", Action::Message("You sell some equipment to the blacksmith.")),
    choice('e', "(E)xit", BACK_TO_SQUARE),
];

const ARCANIST: &[Choice] = &[
    choice('s', "(S)crolls", Action::Message("You buy some scrolls from the arcanist.")),
    choice('p', "(P)otions", Action::Message("You buy some potions from the arcanist.")),
    choice('m', "(M)agic Spells", Action::Message("You learn some magic spells from the arcanist.")),
    choice('e', "(E)xit", BACK_TO_SQUARE),
];

const TRAINER: &[Choice] = &[
    choice('t', "(T)rain", Action::Message("You train with the trainer.")),
    choice('e', "(E)xit", BACK_TO_SQUARE),
];

const DUNGEON_ENTRANCE: &[Choice] = &[
    choice('e', "(E)nter Floor 1", Action::EnterFloor),
    choice('l', "(L)eave", BACK_TO_SQUARE),
    choice('q', "(Q)uit", Action::Quit),
];

/// A quiet room: nothing attacking. It may hide treasure, so searching is worth a try.
const DUNGEON_EXPLORE: &[Choice] = &[
    choice('s', "(S)earch", Action::Search),
    choice('x', "E(x)plore", Action::NextRoom),
    choice('l', "(L)eave Dungeon", Action::LeaveDungeon),
    choice('q', "(Q)uit", Action::Quit),
];

const DUNGEON_BOSS_DOOR: &[Choice] = &[
    choice('e', "(E)nter", Action::EnterBossRoom),
    choice('r', "(R)etreat", Action::LeaveDungeon),
    choice('q', "(Q)uit", Action::Quit),
];

const DUNGEON_STAIRS: &[Choice] = &[
    choice('d', "(D)escend", Action::Descend),
    choice('l', "(L)eave Dungeon", Action::LeaveDungeon),
    choice('q', "(Q)uit", Action::Quit),
];

const DUNGEON_MONSTER: &[Choice] = &[
    choice('a', "(A)ttack", Action::Attack),
    choice('r', "(R)un", Action::Flee),
    choice('q', "(Q)uit", Action::Quit),
];

const DUNGEON_TRAP: &[Choice] = &[
    choice('d', "(D)isarm", Action::DisarmTrap),
    choice('r', "(R)un", Action::EscapeTrap),
    choice('q', "(Q)uit", Action::Quit),
];

const POPUP: &[Choice] = &[
    choice_key(KeyCode::Up, "↑↓ Select", Action::PopupUp),
    choice_key(KeyCode::Down, "", Action::PopupDown),
    choice_key(KeyCode::Enter, "Enter Choose", Action::PopupSelect),
    choice_key(KeyCode::Esc, "Esc Close", Action::PopupClose),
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
    if app.spinner.is_some() {
        return SPINNER;
    }
    if app.popup.is_some() {
        return POPUP;
    }

    match app.location {
        AppLocation::Town(town) => match town {
            TownLocation::TownSquare => TOWN_SQUARE,
            TownLocation::Bank => BANK,
            TownLocation::Temple => TEMPLE,
            TownLocation::Guild => GUILD,
            TownLocation::Blacksmith => BLACKSMITH,
            TownLocation::Arcanist => ARCANIST,
            TownLocation::Trainer => TRAINER,
        },
        AppLocation::Dungeon(dungeon) => match dungeon {
            DungeonLocation::Monster => DUNGEON_MONSTER,
            DungeonLocation::Trap => DUNGEON_TRAP,
            DungeonLocation::Exploring => DUNGEON_EXPLORE,
            DungeonLocation::Entrance => DUNGEON_ENTRANCE,
            DungeonLocation::BossDoor => DUNGEON_BOSS_DOOR,
            DungeonLocation::Stairs => DUNGEON_STAIRS,
        },
    }
}

fn extra_choices(app: &App) -> &'static [Choice] {
    if app.popup.is_some() || app.spinner.is_some() { &[] } else { GLOBAL }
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
        Action::Message(text) => app.buffer.push(text.to_string()),
        Action::Quit => app.running = false,
        Action::EnterFloor => start_floor(app, 1),
        Action::NextRoom => {
            if let Some(run) = app.run.as_mut() {
                run.deck.clear_room();
            }
            enter_room(app);
        }
        Action::Descend => {
            let next = app.run.as_ref().map_or(1, |run| run.floor() + 1);
            app.buffer.push("You descend the stairs...".to_string());
            start_floor(app, next);
        }
        Action::EnterBossRoom => {
            if let Some(run) = app.run.as_mut() {
                run.deck.clear_room(); // the door
            }
            enter_room(app);
        }
        Action::LeaveDungeon => {
            app.buffer.push("You make your way back to the surface.".to_string());
            end_run(app, RunEnd::Left);
        }
        Action::Attack => attack(app),
        Action::Flee => {
            // Running ends the run: there's no slipping past a monster to the next room.
            app.buffer.push("You flee back toward the surface!".to_string());
            end_run(app, RunEnd::Fled);
        }
        Action::Search => search_room(app),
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
        Action::DisarmTrap => {
            app.buffer.push("You disarm the trap!".to_string());
            end_event(app);
        }
        Action::EscapeTrap => {
            app.buffer.push("You run away from the trap.".to_string());
            end_event(app);
        }
        Action::OpenInventory => open_inventory(app),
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
    let text = if to == AppLocation::Town(TownLocation::TownSquare) {
        format!("You leave the {} and head back to the town square.", from.name())
    } else {
        format!("You enter the {}.", to.name())
    };
    app.buffer.push(text);
    if let Some(desc) = to.description() {
        app.buffer.push(desc.to_string());
    }
    app.location = to;
    app.active_enemy = None;

    // Leaving the dungeon by any route ends the run; the next visit starts fresh.
    if !matches!(to, AppLocation::Dungeon(_)) {
        app.run = None;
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

    let hits = enemy.take_hits(&app.character.attack_damage());
    let total: u32 = hits.iter().map(|h| h.dealt).sum();
    app.buffer.push(format!(
        "You hit the {} for {} damage! ({}/{} hits left)",
        enemy.name(),
        total,
        enemy.current_hits,
        enemy.max_hits(),
    ));
    // Only the interesting parts get their own line, so normal hits stay short.
    for hit in &hits {
        if let Some(line) = affinity_message(enemy.name(), hit) {
            app.buffer.push(line);
        }
    }

    if enemy.is_dead() {
        // Bosses get their own defeat text; everything else gets the generic line.
        let boss_text = match app.run.as_ref().and_then(|run| run.deck.current()).map(|r| r.event) {
            Some(RoomEvent::Boss(boss)) => Some(boss.defeat_text.as_str()),
            _ => None,
        };
        match boss_text {
            Some(text) => app.buffer.push(text.to_string()),
            None => app.buffer.push(format!("The {} is defeated!", enemy.name())),
        }
        // Whatever it carried is left in the room, waiting to be searched for.
        let template = enemy.template;
        if let Some(room) = app.run.as_mut().and_then(|run| run.deck.current_mut()) {
            room.event = RoomEvent::Treasure { code: template.treasure_code, level: template.level };
        }
        end_event(app);
    }
}

/// Search the current room. Hidden treasure is rolled and collected; either way the
/// room is left empty, so it can't be searched for loot twice.
fn search_room(app: &mut App) {
    let Some(room) = app.run.as_mut().and_then(|run| run.deck.current_mut()) else {
        return;
    };
    let RoomEvent::Treasure { code, level } = room.event else {
        app.buffer.push("You search the room but find nothing of use.".to_string());
        return;
    };
    room.event = RoomEvent::Empty;

    let loot = match crate::data::treasure_table(code) {
        Some(table) => table.roll(level, &mut rand::rng()),
        None => Vec::new(),
    };
    if loot.is_empty() {
        app.buffer.push("You search the room but find nothing of use.".to_string());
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
            app.buffer.push(format!("You find {amount} gold."));
        }
        Loot::Item(item) => {
            let Some(entry) = InventoryItem::new(&item.id) else { return };
            match app.character.inventory.add(entry) {
                Ok(()) => app.buffer.push(format!("You find: {}", item.name)),
                Err(entry) => {
                    app.buffer.push(format!("You find: {} (your bag is full)", item.name));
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

// ---- Bank ----

/// The player confirmed an amount in the spinner.
fn on_spinner_confirm(app: &mut App, kind: PopupKind, amount: u32) {
    let c = &mut app.character;
    match kind {
        PopupKind::DepositGold => {
            let moved = c.deposit_gold(amount);
            app.buffer.push(format!("You deposit {moved} gold. The bank holds {} gold.", c.bank_gold));
        }
        PopupKind::WithdrawGold => {
            let moved = c.withdraw_gold(amount);
            app.buffer.push(format!("You withdraw {moved} gold. The bank holds {} gold.", c.bank_gold));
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
            0 => app.buffer.push("You have no gold to deposit.".to_string()),
            gold => {
                app.spinner = Some(Spinner::new(kind, "Deposit gold", "gold", 1, gold, gold));
            }
        },
        PopupKind::WithdrawGold => match c.bank_gold {
            0 => app.buffer.push("The bank holds none of your gold.".to_string()),
            banked => {
                app.spinner = Some(Spinner::new(kind, "Withdraw gold", "gold", 1, banked, banked));
            }
        },
        PopupKind::StoreItem => {
            if c.inventory.is_empty() {
                app.buffer.push("Your bag is empty.".to_string());
            } else {
                let title = format!("Store an item ({}/{} in bag)", c.inventory.len(), c.inventory_slots());
                let items = c.inventory.iter().map(|e| e.label()).collect();
                app.popup = Some(Popup::new(kind, title, items));
            }
        }
        PopupKind::RetrieveItem => {
            if c.bank.is_empty() {
                app.buffer.push("You have nothing stored at the bank.".to_string());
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
        app.buffer.push(format!("You store the {label}."));
    }
}

/// Move `quantity` from the bank entry at `index` into the bag, if there's room.
fn move_to_bag(app: &mut App, index: usize, quantity: u32) {
    let c = &mut app.character;
    let Some(entry) = c.bank.remove(index, quantity) else { return };
    let label = entry.label();
    match c.inventory.add(entry) {
        Ok(()) => app.buffer.push(format!("You take the {label} from the bank.")),
        Err(entry) => {
            // No room: put it back. It rejoins its stack in the bank.
            let _ = c.bank.add(entry);
            app.buffer.push(format!("Your bag is full. The {label} stays in the bank."));
        }
    }
}

// ---- Full bag: swap or leave ----

/// If an item is waiting for room in the bag, ask what to drop for it.
fn offer_next_swap(app: &mut App) {
    let Some(found) = app.pending_loot.first() else { return };
    let name = found.template().name.clone();
    let mut items: Vec<String> = app
        .character
        .inventory
        .iter()
        .map(|entry| format!("Drop {}", entry.label()))
        .collect();
    items.push(format!("Leave the {name} behind"));
    app.popup = Some(Popup::new(PopupKind::SwapLoot, format!("Bag full: {name}"), items));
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
        app.buffer.push(format!(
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
        app.buffer.push(format!("You leave the {} behind.", left.template().name));
    }
    offer_next_swap(app);
}

// ---- Dungeon floors ----

const BACK_TO_TOWN: AppLocation = AppLocation::Town(TownLocation::TownSquare);

/// Where the player wakes up after dying.
const WAKE_LOCATION: AppLocation = AppLocation::Town(TownLocation::Temple);

/// Finish the current run. Leaving or escaping returns to the town square. Death loses
/// all the gold being carried (banked gold is safe), and the player wakes up in the temple.
fn end_run(app: &mut App, how: RunEnd) {
    app.run = None;
    app.active_enemy = None;

    match how {
        RunEnd::Left | RunEnd::Fled => go_to(app, BACK_TO_TOWN),
        RunEnd::Died => {
            let lost = app.character.gold;
            app.character.gold = 0;
            // TODO: decide whether waking restores all hits, or only some until the player rests.
            app.character.current_hits = app.character.max_hits;

            app.location = WAKE_LOCATION;
            app.buffer.push(
                "You wake on a cot in the temple, every muscle aching. The Guild Wardens found you \
                 in the dungeon and brought you here to recover."
                    .to_string(),
            );
            if lost > 0 {
                app.buffer.push(format!("Your coin purse is gone. {lost} gold lost."));
            }
        }
    }
}

/// Generate a new deck for `floor` and show its first room.
/// Starts a new run if there isn't one; otherwise the run continues onto the new floor.
fn start_floor(app: &mut App, floor: u32) {
    match Deck::generate(floor, &mut rand::rng()) {
        Ok(deck) => {
            app.buffer.push(format!("Floor {floor}: {}", deck.theme.name));
            match app.run.as_mut() {
                Some(run) => run.next_floor(deck),
                None => app.run = Some(DungeonRun::new(deck, app.character.total_skills())),
            }
            enter_room(app);
        }
        Err(e) => {
            app.buffer.push(format!("The way down is blocked. ({e})"));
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
        app.buffer.push(deck.stairs_description().to_string());
        app.character.dungeon_level = app.character.dungeon_level.max(floor + 1);
        app.location = AppLocation::Dungeon(DungeonLocation::Stairs);
        return;
    };

    app.buffer.push(room.description.to_string());
    if let Some(highlight) = room.highlight {
        app.buffer.push(highlight.to_string());
    }

    let dungeon = |loc| AppLocation::Dungeon(loc);
    app.location = match room.event {
        RoomEvent::Empty => dungeon(DungeonLocation::Exploring),
        RoomEvent::Monster(mob) => {
            app.active_enemy = Some(Enemy::new(mob));
            app.buffer.push(format!("A {} appears!", mob.name));
            dungeon(DungeonLocation::Monster)
        }
        RoomEvent::Trap => dungeon(DungeonLocation::Trap),
        // Hidden: looks like any quiet room until searched.
        RoomEvent::Treasure { .. } => dungeon(DungeonLocation::Exploring),
        RoomEvent::BossDoor(_) => dungeon(DungeonLocation::BossDoor),
        RoomEvent::Boss(boss) => {
            app.active_enemy = Some(Enemy::new(&boss.mob));
            app.buffer.push(format!("The {} rises to face you!", boss.mob.name));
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
        PopupKind::Inventory => {
            // Placeholder: show what the item is. Later: use, drop, equip...
            if let Some(entry) = app.character.inventory.get(index) {
                let item = entry.template();
                app.buffer.push(format!("{}: {}", item.name, item.codex));
            }
        }
        PopupKind::SwapLoot => swap_pending_item(app, index),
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