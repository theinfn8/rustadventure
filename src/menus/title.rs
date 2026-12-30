//! The title screen, character creation, saving, loading, deleting and quitting.

use crate::app::{App, AppLocation};
use crate::character::{Character, SlotRow, SLOT_COUNT};
use crate::save::{self, SaveFile, MAX_NAME_LEN};
use crate::town::Town;
use crate::ui::{MessageLog, Popup, PopupKind, TextInput, TextPurpose};

use super::*;

pub(super) const TITLE: &[Choice] = &[
    choice('n', "(N)ew Character", Action::NewCharacter),
    choice('l', "(L)oad Character", Action::OpenSaves(PopupKind::LoadCharacter)),
    choice('d', "(D)elete Character", Action::OpenSaves(PopupKind::DeleteCharacter)),
    choice('q', "(Q)uit", Action::Exit),
];

/// While typing: letters go into the box (handled before menus); these are hints.
pub(super) const TEXT_INPUT: &[Choice] = &[
    choice_key(KeyCode::Enter, "Enter to confirm", Action::TextConfirm),
    choice_key(KeyCode::Esc, "Esc to cancel", Action::TextCancel),
];

// ---- New character ----

pub(super) fn new_character(app: &mut App) {
    app.text_input = Some(TextInput::new(TextPurpose::CharacterName, "Name your character", MAX_NAME_LEN));
}

pub(super) fn text_confirm(app: &mut App) {
    let Some(input) = app.text_input.take() else { return };
    match input.purpose {
        TextPurpose::CharacterName => {
            let name = input.trimmed().to_string();
            if name.is_empty() {
                app.log.system("Every adventurer needs a name.");
                app.text_input = Some(input); // keep typing
                return;
            }
            choose_starting_discipline(app, name);
        }
    }
}

pub(super) fn text_cancel(app: &mut App) {
    app.text_input = None;
}

fn choose_starting_discipline(app: &mut App, name: String) {
    let choices = crate::data::starting_disciplines();
    if choices.is_empty() {
        // No data offers a starting discipline: start with the default skills.
        create_character(app, Character::new(&name));
        return;
    }
    let items = choices
        .iter()
        .map(|d| {
            let s = d.starting_skills.expect("starting choices have skills");
            format!(
                "{}  Combat {} · Defense {} · Arcana {} · Thievery {}",
                d.name, s.combat, s.defense, s.arcana, s.thievery
            )
        })
        .collect();
    app.pending_name = Some(name);
    app.popup = Some(Popup::new(PopupKind::StartingDiscipline, "Choose your discipline", items));
}

pub(super) fn starting_discipline_chosen(app: &mut App, index: usize) {
    let Some(&discipline) = crate::data::starting_disciplines().get(index) else { return };
    let Some(name) = app.pending_name.take() else { return };
    let mut c = Character::new(&name);
    if let Some(skills) = discipline.starting_skills {
        c.skills = skills;
    }
    c.add_discipline(discipline);
    // Learn everything a level-1 character can, and fill the slots in order.
    let (mut actions, mut wards) = (0, 0);
    for ability in discipline.abilities.iter().filter_map(|id| crate::data::ability(id)) {
        if ability.min_level > c.level {
            continue;
        }
        c.learn(ability);
        let (row, next) = match ability.kind {
            crate::abilities::AbilityKind::Defense => (SlotRow::Wards, &mut wards),
            _ => (SlotRow::Actions, &mut actions),
        };
        if *next < SLOT_COUNT {
            c.set_slot(row, *next, Some(&ability.id));
            *next += 1;
        }
    }
    create_character(app, c);
}

/// Put a brand-new character in the starting town and write their first save.
fn create_character(app: &mut App, character: Character) {
    let town = crate::data::town(crate::data::START_TOWN).expect("start town is checked at load");
    let name = character.name.clone();
    let id = save::next_id();
    enter_game(app, character, town, town.start_index(), id);
    let intro = &crate::data::intro().new_character;
    if !intro.is_empty() {
        app.log.log(intro.clone());
    }
    app.log.loot(format!("Welcome, {name}."));
    go_to(app, app.town_start());
    autosave(app);
}

/// Reset everything about the session and drop the player into a town.
fn enter_game(app: &mut App, character: Character, town: &'static Town, location: usize, id: u32) {
    app.character = character;
    app.town = town;
    app.location = AppLocation::Town(location);
    app.save_id = Some(id);
    app.log = MessageLog::default();
    app.run = None;
    app.active_enemy = None;
    app.active_trap = None;
    app.popup = None;
    app.spinner = None;
    app.text_input = None;
    app.pending_loot.clear();
    app.gear_view = false;
    app.god_mode = false;
    app.attack_cooldown = 0;
    app.attack_cooldown_max = 0;
}

// ---- Load and delete ----

pub(super) fn open_saves(app: &mut App, kind: PopupKind) {
    let saves = save::list();
    if saves.is_empty() {
        app.log.system("There are no saved characters yet. Start with (N)ew Character.");
        return;
    }
    let title = match kind {
        PopupKind::DeleteCharacter => "Delete which character?",
        _ => "Load which character?",
    };
    let items = saves.iter().map(|s| s.label()).collect();
    app.popup = Some(Popup::new(kind, title, items));
}

pub(super) fn load_chosen(app: &mut App, index: usize) {
    let Some(summary) = save::list().into_iter().nth(index) else { return };
    let file = match save::read(summary.id) {
        Ok(file) => file,
        Err(e) => {
            app.log.warn(format!("That save couldn't be read: {e}"));
            return;
        }
    };
    let SaveFile { town, location, slept_at, mut character, .. } = file;

    let removed = save::drop_missing(&mut character);
    let (town, moved) = match crate::data::town(&town) {
        Some(t) => (t, false),
        None => (crate::data::town(crate::data::START_TOWN).expect("start town exists"), true),
    };
    let index = town.index_of(&location).unwrap_or_else(|| town.start_index());

    let name = character.name.clone();
    enter_game(app, character, town, index, summary.id);
    app.log.loot(format!("Welcome back, {name}."));
    if let Some(slept_at) = slept_at {
        wake_up(app, slept_at);
    }
    if moved {
        app.log.warn("The town you were in no longer exists; you find yourself somewhere familiar.");
    }
    if !removed.is_empty() {
        app.log.warn(format!(
            "Some things no longer exist in this world and were removed: {}.",
            removed.join(", ")
        ));
    }
    if let Some(text) = app.location_description(app.location) {
        app.log.log(text);
    }
}

/// Heal for the time spent asleep.
fn wake_up(app: &mut App, slept_at: u64) {
    let c = &mut app.character;
    let missing = c.max_hits.saturating_sub(c.current_hits);
    let healed = save::rest_healing(slept_at).min(missing);
    c.heal(healed);
    let slept = save::ago(slept_at).replace(" ago", "");
    if healed > 0 {
        app.log.log(format!("You wake after resting {slept}. (+{healed} hits)"));
    } else {
        app.log.log(format!("You wake after resting {slept}."));
    }
}

pub(super) fn delete_chosen(app: &mut App, index: usize) {
    let Some(summary) = save::list().into_iter().nth(index) else { return };
    let name = &summary.character.name;
    let items = vec![format!("Keep {name}"), format!("Delete {name} forever")];
    let title = format!("Delete {name} (level {})? This can't be undone.", summary.character.level);
    app.popup = Some(Popup::new(PopupKind::ConfirmDelete(summary.id), title, items));
}

pub(super) fn confirm_delete(app: &mut App, id: u32, index: usize) {
    if index != 1 {
        return; // "Keep"
    }
    let name = save::read(id).map(|f| f.character.name).unwrap_or_else(|_| "That character".into());
    match save::delete(id) {
        Ok(()) => app.log.system(format!("{name} is gone, and the Guild strikes the name from its ledger.")),
        Err(e) => app.log.warn(format!("Couldn't delete the save: {e}")),
    }
}

// ---- Saving ----

/// Write the current character's save. Does nothing if this session has no save
/// (tests). Call after anything worth keeping, such as the end of a run.
pub fn autosave(app: &mut App) {
    if let Err(e) = write_save(app, None) {
        app.log.warn(format!("Saving failed: {e}"));
    }
}

fn write_save(app: &App, slept_at: Option<u64>) -> Result<(), String> {
    let Some(id) = app.save_id else { return Ok(()) };
    // In the dungeon, a save puts you back at the town's start.
    let location = match app.location {
        AppLocation::Town(i) => app.town.locations[i].id.clone(),
        _ => app.town.start.clone(),
    };
    let file = SaveFile {
        version: save::SAVE_VERSION,
        town: app.town.id.clone(),
        location,
        saved_at: save::now(),
        slept_at,
        character: app.character.clone(),
    };
    save::write(id, &file)
}

/// Sleep: save with the time, so resting heals on the next load, and go back
/// to the title screen.
pub(super) fn sleep(app: &mut App) {
    if let Err(e) = write_save(app, Some(save::now())) {
        app.log.warn(format!("Saving failed, so you stay awake: {e}"));
        return;
    }
    let name = app.character.name.clone();
    app.log = MessageLog::default();
    app.log.log(format!("{name} drifts off to sleep. Your progress is saved."));
    app.log.system(format!("While asleep, a character heals {} hit a minute.", save::HEAL_PER_MINUTE));
    app.save_id = None;
    app.location = AppLocation::Title;
}

// ---- Quitting ----

/// In the game, quitting asks first: it doesn't save.
pub(super) fn ask_quit(app: &mut App) {
    let items = vec!["Keep playing".to_string(), "Quit without saving".to_string()];
    let title = "Quit? Anything since your last save (a run's end or Sleep) is lost.";
    app.popup = Some(Popup::new(PopupKind::ConfirmQuit, title, items));
}

pub(super) fn confirm_quit(app: &mut App, index: usize) {
    if index == 1 {
        app.running = false;
    }
}

/// Lines for the title screen's main pane.
pub fn title_lines() -> Vec<Line<'static>> {
    use ratatui::style::Stylize;
    let intro = crate::data::intro();
    let mut lines = vec![Line::from("")];
    if !intro.title.is_empty() {
        lines.push(Line::from(intro.title.clone()).bold().centered());
    }
    if !intro.subtitle.is_empty() {
        lines.push(Line::from(intro.subtitle.clone()).italic().centered());
    }
    for paragraph in &intro.text {
        lines.push(Line::from(""));
        lines.push(Line::from(paragraph.clone()));
    }
    lines
}

use ratatui::text::Line;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::DungeonLocation;
    use crate::dungeon::{Deck, DungeonRun, RunEnd};
    use ratatui::crossterm::event::{KeyEvent, KeyModifiers};

    fn key(app: &mut App, code: KeyCode) {
        handle_key(app, KeyEvent::new(code, KeyModifiers::NONE));
    }
    fn press(app: &mut App, c: char) {
        key(app, KeyCode::Char(c));
    }
    fn type_text(app: &mut App, text: &str) {
        text.chars().for_each(|c| press(app, c));
    }
    fn log_has(app: &App, text: &str) -> bool {
        app.log.lines().iter().any(|l| l.to_string().contains(text))
    }

    /// Title → (N)ew → name → first starting discipline.
    fn create(app: &mut App, name: &str) {
        press(app, 'n');
        type_text(app, name);
        key(app, KeyCode::Enter);
        key(app, KeyCode::Enter);
    }

    #[test]
    fn create_sleep_load_quit_delete() {
        let _ = crate::data::init();
        let dir = std::env::temp_dir().join(format!("rustadventure-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        save::use_saves_dir(dir.clone());

        let mut app = App::at_title();
        assert_eq!(crate::menus::hint_text(&app), "(N)ew Character|(L)oad Character|(D)elete Character|(Q)uit");
        press(&mut app, 'l');
        assert!(log_has(&app, "no saved characters"));

        // A blank name is refused and the box stays open.
        press(&mut app, 'n');
        type_text(&mut app, "   ");
        key(&mut app, KeyCode::Enter);
        assert!(app.text_input.is_some());
        key(&mut app, KeyCode::Esc);
        assert!(app.text_input.is_none());

        // Names keep their case and any characters; Backspace works.
        press(&mut app, 'n');
        type_text(&mut app, "Ada O'Brien-Søx");
        key(&mut app, KeyCode::Backspace);
        key(&mut app, KeyCode::Enter);
        assert_eq!(app.popup.as_ref().unwrap().kind, PopupKind::StartingDiscipline);
        key(&mut app, KeyCode::Enter); // Fire Elementalist (sorted first)
        let c = &app.character;
        assert_eq!(c.name, "Ada O'Brien-Sø");
        assert_eq!((c.skills.combat, c.skills.arcana), (1, 4));
        assert_eq!(c.action_slots[0].as_deref(), Some("fire_bolt"));
        assert_eq!(c.action_slots[1].as_deref(), Some("cauterize"));
        assert_eq!(c.ward_slots[0].as_deref(), Some("ember_ward"));
        assert_eq!(app.save_id, Some(1));
        assert!(dir.join("char_001.json").is_file());
        assert!(matches!(app.location, AppLocation::Town(_)));

        // A run's end saves automatically.
        let town = crate::data::town_data("greyhaven").unwrap();
        let deck = Deck::generate(town, 1, &mut rand::rng()).unwrap();
        app.run = Some(DungeonRun::new(deck, app.character.total_skills()));
        app.run.as_mut().unwrap().xp = 30;
        app.location = AppLocation::Dungeon(DungeonLocation::Exploring);
        crate::menus::end_run(&mut app, RunEnd::Left);
        assert_eq!(save::read(1).unwrap().character.xp, 30);

        // Sleep at the Guild: back to the title, and the save knows when.
        app.character.current_hits = 5;
        press(&mut app, 'g');
        press(&mut app, 's');
        assert_eq!(app.location, AppLocation::Title);
        let mut file = save::read(1).unwrap();
        assert_eq!(file.location, "guild");
        assert!(file.slept_at.is_some());

        // Ten minutes of rest heals 10 on loading.
        file.slept_at = Some(save::now() - 600);
        save::write(1, &file).unwrap();
        create(&mut app, "Ada"); // a second character with the same kind of name is fine
        assert_eq!(app.save_id, Some(2));
        press(&mut app, 'g');
        press(&mut app, 's');
        press(&mut app, 'l');
        let labels: Vec<String> = save::list().iter().map(|s| s.label()).collect();
        assert_eq!(labels.len(), 2);
        let ada1 = labels.iter().position(|l| l.starts_with("Ada O'Brien")).unwrap();
        for _ in 0..ada1 {
            key(&mut app, KeyCode::Down);
        }
        key(&mut app, KeyCode::Enter);
        assert_eq!(app.character.name, "Ada O'Brien-Sø");
        assert_eq!(app.character.current_hits, 15);
        assert!(log_has(&app, "+10 hits"));
        assert_eq!(app.location, AppLocation::Town(app.town.index_of("guild").unwrap()));

        // Quit asks; "Keep playing" is the default.
        press(&mut app, 'e'); // guild → square
        press(&mut app, 'q');
        assert_eq!(app.popup.as_ref().unwrap().kind, PopupKind::ConfirmQuit);
        key(&mut app, KeyCode::Enter);
        assert!(app.running);
        press(&mut app, 'q');
        key(&mut app, KeyCode::Down);
        key(&mut app, KeyCode::Enter);
        assert!(!app.running);

        // Delete: "Keep" first, then really delete.
        let mut app = App::at_title();
        press(&mut app, 'd');
        key(&mut app, KeyCode::Enter); // newest: the second Ada
        assert!(matches!(app.popup.as_ref().unwrap().kind, PopupKind::ConfirmDelete(_)));
        key(&mut app, KeyCode::Enter); // Keep
        assert_eq!(save::list().len(), 2);
        press(&mut app, 'd');
        key(&mut app, KeyCode::Enter);
        key(&mut app, KeyCode::Down);
        key(&mut app, KeyCode::Enter);
        assert_eq!(save::list().len(), 1);
        assert_eq!(save::next_id(), 2);

        // A save that names things the data no longer has still loads, without them.
        let mut file = save::read(1).unwrap();
        file.character.abilities.push(crate::character::LearnedAbility { id: "old_spell".into(), rank: 1, uses: 0 });
        file.character.set_slot(SlotRow::Actions, 3, Some("old_spell"));
        file.character.disciplines.push("lost_art".into());
        file.town = "atlantis".into();
        save::write(1, &file).unwrap();
        press(&mut app, 'l');
        key(&mut app, KeyCode::Enter);
        assert_eq!(app.town.id, "greyhaven");
        assert!(app.character.learned("old_spell").is_none());
        assert_eq!(app.character.action_slots[3], None);
        assert!(log_has(&app, "ability 'old_spell'"));
        assert!(log_has(&app, "no longer exists"));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
