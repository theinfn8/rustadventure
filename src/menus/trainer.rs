//! The trainer: buying disciplines, learning their abilities, training ranks,
//! and choosing which abilities go in the action and ward slots.

use crate::abilities::{Ability, AbilityKind, Discipline, TrainerOffer};
use crate::app::App;
use crate::character::{rank_cap_for_level, SlotRow, SLOT_COUNT};
use crate::ui::{Popup, PopupKind};

pub(super) fn open_trainer_popup(app: &mut App, kind: PopupKind) {
    match kind {
        PopupKind::Disciplines => {
            let offered = offered_disciplines(app);
            if offered.is_empty() {
                app.log.system("This trainer has nothing to teach.");
                return;
            }
            let title = format!("Disciplines ({} gold)", app.character.gold);
            let items = offered.iter().map(|(_, d)| discipline_label(app, d)).collect();
            app.popup = Some(Popup::new(kind, title, items));
        }
        PopupKind::AbilityRanks => {
            let abilities = trainable_abilities(app);
            if abilities.is_empty() {
                app.log.system("You don't know any discipline taught here.");
                return;
            }
            let title = format!("Abilities ({} gold)", app.character.gold);
            let items = abilities.iter().map(|(offer, a)| ability_label(app, offer, a)).collect();
            app.popup = Some(Popup::new(kind, title, items));
        }
        PopupKind::Slots(row) => {
            if slot_choices(app, row).is_empty() {
                app.log.system(format!("You haven't learned any abilities for your {}.", row.name().to_lowercase()));
                return;
            }
            let title = format!("{}: choose a slot", row.name());
            let items = (0..SLOT_COUNT).map(|i| slot_label(app, row, i)).collect();
            app.popup = Some(Popup::new(kind, title, items));
        }
        PopupKind::FillSlot(row, slot) => {
            let title = format!("{} slot {}", row.name(), row.first_key() + slot);
            let mut items: Vec<String> = slot_choices(app, row)
                .iter()
                .map(|&id| fill_label(app, row, slot, id))
                .collect();
            items.push("(empty slot)".to_string());
            app.popup = Some(Popup::new(kind, title, items));
        }
        _ => {}
    }
}

// ---- Disciplines ----

/// The disciplines this town's trainer offers, in town.json order.
fn offered_disciplines(app: &App) -> Vec<(&'static TrainerOffer, &'static Discipline)> {
    app.town
        .trainer
        .iter()
        .filter_map(|offer| crate::data::discipline(&offer.discipline).map(|d| (offer, d)))
        .collect()
}

fn discipline_label(app: &App, d: &Discipline) -> String {
    let c = &app.character;
    if c.has_discipline(&d.id) {
        format!("{}  (known)", d.name)
    } else if c.level < d.min_level {
        format!("{}  {} gold  (needs level {})", d.name, d.cost, d.min_level)
    } else {
        format!("{}  {} gold", d.name, d.cost)
    }
}

pub(super) fn buy_discipline(app: &mut App, index: usize) {
    let Some(&(offer, discipline)) = offered_disciplines(app).get(index) else { return };
    let c = &app.character;
    if c.has_discipline(&discipline.id) {
        app.log.system(format!("You already know the ways of the {}.", discipline.name));
        return;
    }
    if c.level < discipline.min_level {
        app.log.system(format!(
            "The trainer won't teach the {} below level {}.",
            discipline.name, discipline.min_level
        ));
        return;
    }
    if c.gold < discipline.cost {
        app.log.system(format!(
            "The {} costs {} gold. You carry {}.",
            discipline.name, discipline.cost, c.gold
        ));
        return;
    }

    let c = &mut app.character;
    c.gold -= discipline.cost;
    c.add_discipline(discipline);
    app.log.log(format!(
        "You pay {} gold and begin your training as a {}.",
        discipline.cost, discipline.name
    ));

    // Every ability taught here that the character is high enough level for.
    let mut learned = Vec::new();
    for ability in discipline_abilities(discipline) {
        if offer.teaches(ability) && app.character.level >= ability.min_level {
            app.character.learn(ability);
            learned.push(ability.name.as_str());
        }
    }
    if !learned.is_empty() {
        app.log.loot(format!("You learn {}.", join_names(&learned)));
    }
    open_trainer_popup(app, PopupKind::Disciplines);
}

// ---- Abilities ----

/// What the trainer can do with an ability, for this character, right now.
enum Training {
    /// Not learned and the character is too low level.
    NeedsLevel(u32),
    /// Not learned yet; learning is free once the discipline is owned.
    Learn,
    /// At the ability's own max rank.
    MaxRank(u32),
    /// This trainer can't take it any higher.
    TrainerLimit(u32),
    /// The character's level caps the rank.
    LevelCap { rank: u32, level_needed: u32 },
    /// Not enough uses yet for the next rank.
    Practice { rank: u32, uses: u32, needed: u32 },
    /// Ready: pay the cost to reach the next rank.
    Ready { rank: u32, cost: u32 },
}

fn training(app: &App, offer: &TrainerOffer, ability: &Ability) -> Training {
    let c = &app.character;
    let Some(learned) = c.learned(&ability.id) else {
        return if c.level < ability.min_level {
            Training::NeedsLevel(ability.min_level)
        } else {
            Training::Learn
        };
    };
    let rank = learned.rank;
    let next = rank + 1;
    if next > ability.max_rank() {
        return Training::MaxRank(rank);
    }
    if next > offer.rank_limit(ability) {
        return Training::TrainerLimit(rank);
    }
    if next > rank_cap_for_level(c.level) {
        return Training::LevelCap { rank, level_needed: 2 * (next - 1) };
    }
    let needed = ability.uses_for_rank(next).expect("next is within max rank");
    // God mode skips the practice, for testing.
    if learned.uses < needed && !app.god_mode {
        return Training::Practice { rank, uses: learned.uses, needed };
    }
    let cost = ability.train_cost_for(next).expect("next is within max rank");
    Training::Ready { rank, cost }
}

/// Every ability the trainer teaches from the character's disciplines, each once.
fn trainable_abilities(app: &App) -> Vec<(&'static TrainerOffer, &'static Ability)> {
    let mut out: Vec<(&'static TrainerOffer, &'static Ability)> = Vec::new();
    for (offer, discipline) in offered_disciplines(app) {
        if !app.character.has_discipline(&discipline.id) {
            continue;
        }
        for ability in discipline_abilities(discipline) {
            let seen = out.iter().any(|(_, a)| a.id == ability.id);
            if offer.teaches(ability) && !seen {
                out.push((offer, ability));
            }
        }
    }
    out
}

fn ability_label(app: &App, offer: &TrainerOffer, ability: &Ability) -> String {
    let name = format!("{} ({})", ability.name, kind_name(ability.kind));
    match training(app, offer, ability) {
        Training::NeedsLevel(level) => format!("{name}  needs level {level}"),
        Training::Learn => format!("{name}  learn"),
        Training::MaxRank(rank) => format!("{name}  rank {rank} (max)"),
        Training::TrainerLimit(rank) => format!("{name}  rank {rank} (max here)"),
        Training::LevelCap { rank, level_needed } => {
            format!("{name}  rank {rank}  (level {level_needed} for more)")
        }
        Training::Practice { rank, uses, needed } => format!("{name}  rank {rank}  {uses}/{needed} uses"),
        Training::Ready { rank, cost } => format!("{name}  rank {rank} → {}  {cost} gold", rank + 1),
    }
}

pub(super) fn train_ability(app: &mut App, index: usize) {
    let Some(&(offer, ability)) = trainable_abilities(app).get(index) else { return };
    let name = &ability.name;
    match training(app, offer, ability) {
        Training::NeedsLevel(level) => {
            app.log.system(format!("You need to be level {level} to learn {name}."));
        }
        Training::Learn => {
            app.character.learn(ability);
            app.log.loot(format!("You learn {name}."));
        }
        Training::MaxRank(_) => app.log.system(format!("{name} can't be trained any further.")),
        Training::TrainerLimit(rank) => app.log.system(format!(
            "The trainer here can't take {name} past rank {rank}. Another town may teach more."
        )),
        Training::LevelCap { rank, level_needed } => app.log.system(format!(
            "You need to be level {level_needed} to train {name} to rank {}.",
            rank + 1
        )),
        Training::Practice { uses, needed, .. } => app.log.system(format!(
            "{name} needs {} more uses before it can be trained.",
            needed - uses
        )),
        Training::Ready { rank, cost } => {
            if app.character.gold < cost {
                app.log.system(format!(
                    "Training {name} costs {cost} gold. You carry {}.",
                    app.character.gold
                ));
                return;
            }
            app.character.gold -= cost;
            if let Some(learned) = app.character.learned_mut(&ability.id) {
                learned.rank = rank + 1;
            }
            app.log.loot(format!("You pay {cost} gold. {name} rises to rank {}.", rank + 1));
        }
    }
    open_trainer_popup(app, PopupKind::AbilityRanks);
}

// ---- Slots ----

/// "1  Fire Bolt II" or "1  (empty)".
fn slot_label(app: &App, row: SlotRow, index: usize) -> String {
    let key = row.first_key() + index;
    match app.character.slotted(row, index) {
        Some(learned) => format!("{key}  {}", learned.display_name()),
        None => format!("{key}  (empty)"),
    }
}

/// Learned abilities that fit a row, in the order they were learned.
fn slot_choices(app: &App, row: SlotRow) -> Vec<&str> {
    app.character
        .abilities
        .iter()
        .filter(|a| row.fits(a.template().kind))
        .map(|a| a.id.as_str())
        .collect()
}

/// An ability in the fill list, noting where it already sits and any gear it
/// needs that isn't worn (it can still be slotted; it just won't work yet).
fn fill_label(app: &App, row: SlotRow, slot: usize, id: &str) -> String {
    let c = &app.character;
    let Some(learned) = c.learned(id) else { return id.to_string() };
    let mut label = learned.display_name();
    if let Some(at) = c.slots(row).iter().position(|s| s.as_deref() == Some(id)) {
        if at == slot {
            label.push_str("  (here)");
        } else {
            label.push_str(&format!("  (in slot {})", row.first_key() + at));
        }
    }
    if let Some(unmet) = learned.template().requirements.iter().find(|r| !r.met_by(&c.gear)) {
        label.push_str(&format!("  [{}]", unmet.describe()));
    }
    label
}

pub(super) fn choose_slot(app: &mut App, row: SlotRow, index: usize) {
    open_trainer_popup(app, PopupKind::FillSlot(row, index));
}

pub(super) fn fill_slot(app: &mut App, row: SlotRow, slot: usize, index: usize) {
    let choices = slot_choices(app, row);
    let id = choices.get(index).map(|id| id.to_string()); // past the end: "(empty slot)"
    let key = row.first_key() + slot;
    match &id {
        Some(id) => {
            app.character.set_slot(row, slot, Some(id));
            let name = app.character.learned(id).map(|l| l.display_name()).unwrap_or_default();
            app.log.log(format!("{name} is ready on key {key}."));
        }
        None => {
            app.character.set_slot(row, slot, None);
            app.log.log(format!("Slot {key} is now empty."));
        }
    }
    open_trainer_popup(app, PopupKind::Slots(row));
}

// ---- Helpers ----

fn discipline_abilities(discipline: &Discipline) -> impl Iterator<Item = &'static Ability> + '_ {
    discipline.abilities.iter().filter_map(|id| crate::data::ability(id))
}

fn kind_name(kind: AbilityKind) -> &'static str {
    match kind {
        AbilityKind::Attack => "attack",
        AbilityKind::Defense => "defense",
        AbilityKind::Misc => "misc",
    }
}

/// "A", "A and B", "A, B and C".
fn join_names(names: &[&str]) -> String {
    match names {
        [] => String::new(),
        [one] => one.to_string(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    fn press(app: &mut App, code: KeyCode) {
        super::super::handle_key(app, KeyEvent::new(code, KeyModifiers::NONE));
    }

    fn last_log(app: &App) -> String {
        app.log.lines().last().map(|l| l.to_string()).unwrap_or_default()
    }

    fn labels(app: &App) -> Vec<String> {
        trainable_abilities(app).iter().map(|(o, a)| ability_label(app, o, a)).collect()
    }

    #[test]
    fn buy_learn_and_train() {
        let _ = crate::data::init();
        let mut app = App::new();
        app.character.gold = 30;

        // Square → trainer → (L)earn Discipline, with too little gold.
        press(&mut app, KeyCode::Char('t'));
        press(&mut app, KeyCode::Char('l'));
        assert_eq!(app.popup.as_ref().unwrap().kind, PopupKind::Disciplines);
        press(&mut app, KeyCode::Enter);
        assert!(last_log(&app).contains("costs 150 gold"), "{}", last_log(&app));
        assert!(app.character.disciplines.is_empty());
        app.popup = None;

        // With the gold: buy Fire Elementalist and learn all three abilities.
        app.character.gold = 1000;
        press(&mut app, KeyCode::Char('l'));
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.character.gold, 850);
        assert!(app.character.has_discipline("fire_elementalist"));
        assert_eq!(app.character.abilities.len(), 3);
        // Buying it again is refused.
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.character.gold, 850);
        app.popup = None;

        // (R)ank-up Ability: level 1 caps every rank at 1.
        press(&mut app, KeyCode::Char('r'));
        assert_eq!(app.popup.as_ref().unwrap().kind, PopupKind::AbilityRanks);
        println!("{:#?}", labels(&app));
        assert!(labels(&app)[0].contains("level 2 for more"));

        // Level 2, no practice yet.
        app.character.level = 2;
        assert!(labels(&app)[0].contains("0/10 uses"));
        press(&mut app, KeyCode::Enter);
        assert!(last_log(&app).contains("10 more uses"));
        assert_eq!(app.character.learned("fire_bolt").unwrap().rank, 1);

        // Practice to the threshold: counting stops there.
        let bolt = app.character.learned_mut("fire_bolt").unwrap();
        for _ in 0..15 {
            bolt.add_use();
        }
        assert_eq!(bolt.uses, 10);
        assert!(bolt.ready_to_train());
        assert!(labels(&app)[0].contains("rank 1 → 2  40 gold"));
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.character.learned("fire_bolt").unwrap().rank, 2);
        assert_eq!(app.character.gold, 810);

        // Rank 3 needs level 4; at level 10 the trainer's max of 3 stops rank 4.
        assert!(labels(&app)[0].contains("level 4 for more"));
        app.character.level = 10;
        app.god_mode = true; // skips the uses
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.character.learned("fire_bolt").unwrap().rank, 3);
        assert!(labels(&app)[0].contains("max here"));
        press(&mut app, KeyCode::Enter);
        assert!(last_log(&app).contains("can't take Fire Bolt past rank 3"));
        println!("{:#?}", labels(&app));
    }

    #[test]
    fn set_slots() {
        let _ = crate::data::init();
        let mut app = App::new();
        app.character.gold = 1000;
        press(&mut app, KeyCode::Char('t'));

        // Nothing learned yet.
        press(&mut app, KeyCode::Char('a'));
        assert!(app.popup.is_none());

        // Learn Grove Warden (second in the list).
        press(&mut app, KeyCode::Char('l'));
        press(&mut app, KeyCode::Down);
        press(&mut app, KeyCode::Enter);
        app.popup = None;
        assert!(app.character.has_discipline("grove_warden"));

        // Set (A)ctions → slot 1 → Stone Throw.
        press(&mut app, KeyCode::Char('a'));
        assert_eq!(app.popup.as_ref().unwrap().kind, PopupKind::Slots(SlotRow::Actions));
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.popup.as_ref().unwrap().kind, PopupKind::FillSlot(SlotRow::Actions, 0));
        // Actions offer Stone Throw and Mending Moss, plus "(empty slot)". No wards.
        let labels = |app: &App| slot_choices(app, SlotRow::Actions).iter().map(|&id| fill_label(app, SlotRow::Actions, 0, id)).collect::<Vec<_>>();
        assert_eq!(labels(&app), ["Stone Throw", "Mending Moss"]);
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.character.action_slots[0].as_deref(), Some("stone_throw"));
        assert_eq!(app.popup.as_ref().unwrap().kind, PopupKind::Slots(SlotRow::Actions));

        // Put Stone Throw in slot 3: it moves out of slot 1.
        press(&mut app, KeyCode::Down);
        press(&mut app, KeyCode::Down);
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.character.action_slots[0], None);
        assert_eq!(app.character.action_slots[2].as_deref(), Some("stone_throw"));

        // Clear slot 3 with "(empty slot)", the last entry.
        press(&mut app, KeyCode::Down);
        press(&mut app, KeyCode::Down);
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Up);
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.character.action_slots[2], None);
        app.popup = None;

        // Set (W)ards offers only Thorn Armor, which notes it can't be worn with heavy armor.
        press(&mut app, KeyCode::Char('w'));
        press(&mut app, KeyCode::Enter);
        let wards = slot_choices(&app, SlotRow::Wards);
        assert_eq!(wards, ["thorn_armor"]);
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.character.ward_slots[0].as_deref(), Some("thorn_armor"));
        assert_eq!(slot_label(&app, SlotRow::Wards, 0), "5  Thorn Armor");

        // Rank shows as a numeral.
        app.character.learned_mut("thorn_armor").unwrap().rank = 3;
        assert_eq!(slot_label(&app, SlotRow::Wards, 0), "5  Thorn Armor III");
    }
}
