//! Moving around town, traveling between towns, and turning town data into menus.

use ratatui::crossterm::event::KeyCode;
use crate::app::{App, AppLocation, DungeonLocation};
use crate::character::SlotRow;
use crate::town::{BankService, Town, TownAction, TrainerService};
use crate::ui::PopupKind;

use super::*;

pub(super) fn go_to(app: &mut App, to: AppLocation) {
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
pub(super) fn warn_if_underleveled(app: &mut App) {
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
pub(super) fn travel(app: &mut App, town_id: &str) {
    let Some(town) = crate::data::town(town_id) else { return };
    app.town = town;
    app.location = town.start_index_location();
    app.log.log(format!("You travel to {}.", town.name));
    if let Some(desc) = app.location_description(app.location) {
        app.log.log(desc.to_string());
    }
}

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
pub(super) fn town_action(town: &Town, action: &'static TownAction) -> Action {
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
        TownAction::Trainer { service } => Action::OpenTrainer(match service {
            TrainerService::Disciplines => PopupKind::Disciplines,
            TrainerService::AbilityRanks => PopupKind::AbilityRanks,
            TrainerService::SetActions => PopupKind::Slots(SlotRow::Actions),
            TrainerService::SetWards => PopupKind::Slots(SlotRow::Wards),
        }),
        TownAction::RaiseLevel => Action::RaiseLevel,
        TownAction::Sleep => Action::Sleep,
        TownAction::Pray => Action::Pray,
        TownAction::Travel { town } => Action::Travel(town),
        TownAction::Quit => Action::Quit,
    }
}