//! The bank: gold, storing and retrieving items, and changing gear.

use crate::app::App;
use crate::character::{GearChange, Slot, Source};
use crate::items::EquipLocation;
use crate::ui::{Popup, PopupKind, Spinner};


/// The player confirmed an amount in the spinner.
pub(super) fn on_spinner_confirm(app: &mut App, kind: PopupKind, amount: u32) {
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
pub(super) fn open_bank_popup(app: &mut App, kind: PopupKind) {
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
pub(super) fn reopen_if_not_empty(app: &mut App, kind: PopupKind) {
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
pub(super) fn store_item(app: &mut App, index: usize) {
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
pub(super) fn retrieve_item(app: &mut App, index: usize) {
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
pub(super) fn move_to_bank(app: &mut App, index: usize, quantity: u32) {
    let c = &mut app.character;
    let Some(entry) = c.inventory.remove(index, quantity) else { return };
    let label = entry.label();
    // The bank is unlimited, so this always succeeds.
    if c.bank.add(entry).is_ok() {
        app.log.log(format!("You store the {label}."));
    }
}

/// Move `quantity` from the bank entry at `index` into the bag, if there's room.
pub(super) fn move_to_bag(app: &mut App, index: usize, quantity: u32) {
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

/// Every equippable item in the bag and the bank, in the order the popup lists them.
pub(super) fn equippable(app: &App) -> Vec<(Source, usize)> {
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
pub(super) fn gear_label(app: &App, from: Source, index: usize) -> String {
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
        Some(EquipLocation::Shield) => "shield",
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
pub(super) fn worn_slots(app: &App) -> Vec<Slot> {
    Slot::ALL.into_iter().filter(|&slot| app.character.gear.get(slot).is_some()).collect()
}

/// The player picked an item from the equip list.
pub(super) fn equip_gear(app: &mut App, index: usize) {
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
pub(super) fn unequip_gear(app: &mut App, index: usize) {
    let Some(&slot) = worn_slots(app).get(index) else { return };
    if let Some(change) = app.character.unequip(slot) {
        report_gear_change(app, &change);
        if !worn_slots(app).is_empty() {
            open_bank_popup(app, PopupKind::UnequipGear);
        }
    }
}

/// Say what came off and what had to move because the bag got smaller.
pub(super) fn report_gear_change(app: &mut App, change: &GearChange) {
    for item in &change.removed {
        app.log.system(format!("You take off the {} and store it in the bank.", item.label()));
    }
    for item in &change.overflow {
        app.log.system(format!("Your bag is smaller now. The {} goes into the bank.", item.label()));
    }
}