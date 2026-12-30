//! What the player can do: key handling, menus, and the actions behind them.
//! This file holds the parts every action passes through; each kind of action
//! lives in its own submodule.

mod ability_use;
mod bank;
mod dungeon;
mod fight;
mod guild;
mod items;
mod title;
mod town;
mod trainer;
mod traps;

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind};
use crate::app::{App, AppLocation, DungeonLocation};
use crate::character::SlotRow;
use crate::dungeon::RunEnd;
use crate::ui::{Popup, PopupKind};

// Each submodule's functions, for apply() and for the other submodules.
use ability_use::*;
use bank::*;
use dungeon::*;
use fight::*;
use guild::*;
use items::*;
use title::*;
use town::*;
use trainer::*;
use traps::*;

// What the rest of the game uses from here.
pub use ability_use::{ward_aftermath, ward_triggers};
pub use dungeon::end_run;
pub use title::{autosave, title_lines};
pub use town::build_town_menu;
pub use traps::{build_trap_menu, trap_goes_off};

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
    /// Title screen: start naming a new character.
    NewCharacter,
    /// Title screen: list saves to load or delete.
    OpenSaves(PopupKind),
    /// Close the game straight away (title screen only; in game, Quit asks first).
    Exit,
    /// Finish or cancel typing in the text box.
    TextConfirm,
    TextCancel,
    /// Save with the time and go back to the title screen.
    Sleep,
    /// Open the Guild's level-up choice.
    RaiseLevel,
    Pray,
    /// Open one of the bank's popups.
    OpenBank(PopupKind),
    /// Open one of the trainer's popups.
    OpenTrainer(PopupKind),
    /// Use counter number N of the sprung trap.
    TrapCounter(usize),
    EnterFloor,
    NextRoom,
    Descend,
    EnterBossRoom,
    LeaveDungeon,
    OpenInventory,
    /// Open the Ability Book: use an ability in a run, read about it in town.
    OpenAbilityBook,
    /// Use the ability in this slot (keys 1-8).
    UseSlot(SlotRow, usize),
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
    choice('k', "", Action::OpenAbilityBook),
    choice('1', "", Action::UseSlot(SlotRow::Actions, 0)),
    choice('2', "", Action::UseSlot(SlotRow::Actions, 1)),
    choice('3', "", Action::UseSlot(SlotRow::Actions, 2)),
    choice('4', "", Action::UseSlot(SlotRow::Actions, 3)),
    choice('5', "", Action::UseSlot(SlotRow::Wards, 0)),
    choice('6', "", Action::UseSlot(SlotRow::Wards, 1)),
    choice('7', "", Action::UseSlot(SlotRow::Wards, 2)),
    choice('8', "", Action::UseSlot(SlotRow::Wards, 3)),
];

/// Keys that work everywhere, so town data may not use them.
pub const GLOBAL_KEYS: &[char] = &['i', 'v', 'k', '1', '2', '3', '4', '5', '6', '7', '8'];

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
    if app.text_input.is_some() {
        return TEXT_INPUT;
    }
    if app.spinner.is_some() {
        return SPINNER;
    }
    if app.popup.is_some() {
        return POPUP;
    }

    match app.location {
        AppLocation::Title => TITLE,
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
    let busy = app.popup.is_some() || app.spinner.is_some() || app.gear_view || app.text_input.is_some();
    if busy || app.location == AppLocation::Title { &[] } else { GLOBAL }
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

    // Typing goes into the text box, letters exactly as typed.
    if let (Some(input), KeyCode::Char(c)) = (app.text_input.as_mut(), key.code) {
        input.push(c);
        return;
    }
    if let (Some(input), KeyCode::Backspace) = (app.text_input.as_mut(), key.code) {
        input.backspace();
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
        Action::Quit => ask_quit(app),
        Action::Exit => app.running = false,
        Action::NewCharacter => new_character(app),
        Action::OpenSaves(kind) => open_saves(app, kind),
        Action::TextConfirm => text_confirm(app),
        Action::TextCancel => text_cancel(app),
        Action::Sleep => sleep(app),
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
        Action::RaiseLevel => open_raise_level(app),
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
        Action::OpenTrainer(kind) => open_trainer_popup(app, kind),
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
        Action::OpenAbilityBook => open_ability_book(app),
        Action::UseSlot(row, index) => use_slot(app, row, index),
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
        PopupKind::Disciplines => buy_discipline(app, index),
        PopupKind::AbilityRanks => train_ability(app, index),
        PopupKind::AbilityBook => book_select(app, index),
        PopupKind::RaiseLevel => raise_level(app, index),
        PopupKind::StartingDiscipline => starting_discipline_chosen(app, index),
        PopupKind::LoadCharacter => load_chosen(app, index),
        PopupKind::DeleteCharacter => delete_chosen(app, index),
        PopupKind::ConfirmDelete(id) => confirm_delete(app, id, index),
        PopupKind::ConfirmQuit => confirm_quit(app, index),
        PopupKind::Slots(row) => choose_slot(app, row, index),
        PopupKind::FillSlot(row, slot) => fill_slot(app, row, slot, index),
        // Gold amounts use the spinner, not a list (see on_spinner_confirm).
        PopupKind::DepositGold
        | PopupKind::WithdrawGold
        | PopupKind::StoreAmount(_)
        | PopupKind::RetrieveAmount(_) => {}
    }
}