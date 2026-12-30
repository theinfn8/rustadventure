//! All game data: loaded once at startup from the base game's data folder and
//! any mods (see `sources`), merged by id (see `layer`), then checked as a whole.

mod checks;
mod layer;
mod load;
mod sources;

pub use sources::app_dir;

use std::collections::{HashMap, HashSet};
use std::error::Error;
use std::sync::OnceLock;

use crate::abilities::{self, Ability, Discipline};
use crate::combat::Mob;
use crate::dungeon::{Boss, Theme, Trap};
use crate::items::{Item, Rarity, TreasureTable};
use crate::menus::{build_town_menu, build_trap_menu, Choice};
use crate::town::{Town, TownAction};

use load::{into_map, Raw};

/// The town a new game starts in.
pub const START_TOWN: &str = "greyhaven";

/// Shared items can't be this rare or rarer: rare finds belong to a town.
const MAX_SHARED_RARITY: Rarity = Rarity::Uncommon;

/// The title screen's words (intro.json). Every field is optional.
#[derive(Debug, Clone, Default, serde::Deserialize)]
#[serde(default)]
pub struct Intro {
    pub title: String,
    pub subtitle: String,
    /// Paragraphs shown under the title.
    pub text: Vec<String>,
    /// Shown when a new character arrives in town.
    pub new_character: String,
}

/// Everything loaded from the data folder and mods.
pub struct GameData {
    /// The title screen's words.
    pub intro: Intro,
    /// Every item from every file, so any item ID resolves anywhere.
    pub items: HashMap<String, Item>,
    /// IDs of the shared items (items.json at the top), which every town's dungeon can drop.
    pub shared_item_ids: Vec<String>,
    /// Every regular mob from every town, by ID.
    pub mobs: HashMap<String, Mob>,
    pub treasure: HashMap<u32, TreasureTable>,
    pub towns: HashMap<String, TownData>,
    /// Every ability (abilities/*.json), by ID.
    pub abilities: HashMap<String, Ability>,
    /// Every discipline (disciplines/*.json), by ID.
    pub disciplines: HashMap<String, Discipline>,
    /// Names of the mods that were loaded, in load order.
    pub mods: Vec<String>,
    /// One line for each entry a mod replaced, for the title screen.
    pub load_notes: Vec<String>,
}

/// One town and its dungeon.
pub struct TownData {
    pub town: Town,
    /// Folder its town.json came from, for error messages.
    pub folder: String,
    /// Items unique to this town (its own items.json).
    pub item_ids: Vec<String>,
    /// This dungeon's regular mobs.
    pub mob_ids: Vec<String>,
    pub bosses: Vec<Boss>,
    pub themes: Vec<Theme>,
    /// This dungeon's traps (from its traps.json, if it has one).
    pub traps: Vec<Trap>,
}

static GAME_DATA: OnceLock<GameData> = OnceLock::new();

/// Each town's menus, built once from the town data: town id → one menu per location.
static TOWN_MENUS: OnceLock<HashMap<String, Vec<Vec<Choice>>>> = OnceLock::new();

/// Each trap's counter menu, by trap id.
static TRAP_MENUS: OnceLock<HashMap<String, Vec<Choice>>> = OnceLock::new();

// ---- Loading ----

/// Call once at startup: read every source, merge, check, and store.
pub fn init() -> Result<(), Box<dyn Error>> {
    let sources = sources::sources();
    let mods = sources.iter().skip(1).map(|s| s.name.clone()).collect();
    let raw = load::read_all(&sources)?;
    let (data, treasure_files) = build(raw, mods)?;

    GAME_DATA.set(data).map_err(|_| "game data already initialized")?;

    // Menus point into the loaded town data, so they're built once it's in place.
    let menus = get()
        .towns
        .values()
        .map(|t| (t.town.id.clone(), build_town_menu(&t.town)))
        .collect();
    let _ = TOWN_MENUS.set(menus);
    let trap_menus = get()
        .towns
        .values()
        .flat_map(|t| t.traps.iter())
        .map(|trap| (trap.id.clone(), build_trap_menu(trap)))
        .collect();
    let _ = TRAP_MENUS.set(trap_menus);

    // These checks look items up through the loaded data, so they run last.
    checks::validate_treasure(&treasure_files)?;
    Ok(())
}

/// Check the merged entries and turn them into the game's data.
fn build(raw: Raw, mods: Vec<String>) -> Result<(GameData, HashMap<u32, String>), Box<dyn Error>> {
    let Raw { intro, shared_items, treasure, abilities, disciplines, mut towns, town_order, notes } = raw;
    let intro = intro.map(|e| e.value).unwrap_or_default();

    // Shared items.
    let mut items = HashMap::new();
    let mut item_files: HashMap<String, String> = HashMap::new();
    let mut shared_item_ids = Vec::new();
    for (id, entry) in shared_items.into_entries() {
        let item = entry.value;
        item.validate().map_err(|e| format!("{}: {e}", entry.file))?;
        if item.rarity > MAX_SHARED_RARITY && item.can_drop() {
            return Err(format!(
                "{}: '{id}' is {:?}; rare and legendary items belong in a town's items.json",
                entry.file, item.rarity
            )
            .into());
        }
        shared_item_ids.push(id.clone());
        item_files.insert(id.clone(), entry.file);
        items.insert(id, item);
    }

    // Towns.
    let mut mobs: HashMap<String, Mob> = HashMap::new();
    let mut mob_files: HashMap<String, String> = HashMap::new();
    let mut town_map = HashMap::new();
    for name in town_order {
        let raw_town = towns.remove(&name).expect("every name in the order has a town");
        let Some(town_entry) = raw_town.town else {
            return Err(format!("{}: a town folder needs a town.json (in the base game or a mod)", raw_town.folders.join(", ")).into());
        };
        let town = town_entry.value;
        let town_file = town_entry.file;
        if town.id != name {
            return Err(format!("{town_file}: the town id '{}' must match its folder name '{name}'", town.id).into());
        }
        checks::validate_town(&town, &town_file)?;
        let folder = std::path::Path::new(&town_file)
            .parent()
            .map_or(town_file.clone(), |p| p.to_string_lossy().into_owned());

        let mut item_ids = Vec::new();
        for (id, entry) in raw_town.items.into_entries() {
            entry.value.validate().map_err(|e| format!("{}: {e}", entry.file))?;
            if let Some(other) = item_files.get(&id) {
                return Err(format!("{}: item id '{id}' is already used in {other}", entry.file).into());
            }
            item_files.insert(id.clone(), entry.file);
            items.insert(id.clone(), entry.value);
            item_ids.push(id);
        }

        let mut mob_ids = Vec::new();
        for (id, entry) in raw_town.mobs.into_entries() {
            entry.value.validate().map_err(|e| format!("{}: {e}", entry.file))?;
            if let Some(other) = mob_files.get(&id) {
                return Err(format!("{}: mob id '{id}' is already used in {other}", entry.file).into());
            }
            mob_files.insert(id.clone(), entry.file);
            mobs.insert(id.clone(), entry.value);
            mob_ids.push(id);
        }

        let mut bosses = Vec::new();
        for (_, entry) in raw_town.bosses.into_entries() {
            entry.value.mob.validate().map_err(|e| format!("{}: {e}", entry.file))?;
            bosses.push(entry);
        }

        let mut theme_files = files_of(raw_town.themes.iter().map(|(_, e)| e.file.as_str()));
        if theme_files.is_empty() {
            theme_files = format!("{folder}/themes.json");
        }
        let themes: Vec<Theme> = raw_town.themes.into_entries().into_iter().map(|(_, e)| e.value).collect();
        checks::validate_themes(&themes, &theme_files)?;

        let mut traps = Vec::new();
        for (_, entry) in raw_town.traps.into_entries() {
            entry.value.validate().map_err(|e| format!("{}: {e}", entry.file))?;
            traps.push(entry.value);
        }

        town_map.insert(name, (TownData { town, folder, item_ids, mob_ids, bosses: Vec::new(), themes, traps }, bosses));
    }
    // A boss can't share an id with any town's regular mob.
    let mut towns_done = HashMap::new();
    for (name, (mut data, bosses)) in town_map {
        for entry in bosses {
            if let Some(other) = mob_files.get(&entry.value.mob.id) {
                return Err(format!("{}: '{}' is also a regular mob in {other}", entry.file, entry.value.mob.id).into());
            }
            data.bosses.push(entry.value);
        }
        towns_done.insert(name, data);
    }
    let towns = towns_done;

    if !towns.contains_key(START_TOWN) {
        return Err(format!("no town with the id '{START_TOWN}' (data/towns/{START_TOWN}/town.json)").into());
    }
    // Travel can only be checked once every town is known.
    for data in towns.values() {
        for spot in &data.town.locations {
            for choice in &spot.choices {
                if let TownAction::Travel { town } = &choice.action {
                    if !towns.contains_key(town) {
                        return Err(format!(
                            "{}: '{}' has a choice traveling to '{town}', which isn't a town",
                            data.folder, spot.id
                        )
                        .into());
                    }
                }
            }
        }
    }

    // Treasure tables.
    let mut treasure_map = HashMap::new();
    let mut treasure_files = HashMap::new();
    for (code, entry) in treasure.into_entries() {
        treasure_files.insert(code, entry.file);
        treasure_map.insert(code, entry.value);
    }

    // Abilities, after every item is known so requirement tags can be checked.
    let known_tags: HashSet<String> = items
        .values()
        .flat_map(|i| i.all_tags().into_iter().map(str::to_lowercase))
        .collect();
    for (_, entry) in abilities.iter() {
        entry.value.validate(&known_tags).map_err(|e| format!("{}: {e}", entry.file))?;
    }
    let (abilities, _) = into_map(abilities);
    for (_, entry) in disciplines.iter() {
        entry.value.validate(&abilities).map_err(|e| format!("{}: {e}", entry.file))?;
    }
    let (disciplines, _) = into_map(disciplines);
    for data in towns.values() {
        abilities::validate_trainer(&data.town.trainer, &disciplines)
            .map_err(|e| format!("{}/town.json: {e}", data.folder))?;
    }

    let data = GameData {
        intro,
        items,
        shared_item_ids,
        mobs,
        treasure: treasure_map,
        towns,
        abilities,
        disciplines,
        mods,
        load_notes: notes,
    };
    Ok((data, treasure_files))
}

/// "a.json" or "a.json, b.json": the distinct files some entries came from.
fn files_of<'a>(files: impl Iterator<Item = &'a str>) -> String {
    let mut seen: Vec<&str> = Vec::new();
    for f in files {
        if !seen.contains(&f) {
            seen.push(f);
        }
    }
    seen.join(", ")
}

// ---- Lookups ----

/// Access from anywhere after init().
pub fn get() -> &'static GameData {
    GAME_DATA.get().expect("data::init() was not called")
}

/// Any item, from any file.
pub fn item(id: &str) -> Option<&'static Item> {
    get().items.get(id)
}

pub fn intro() -> &'static Intro {
    &get().intro
}

/// Disciplines a new character can start with, by name.
pub fn starting_disciplines() -> Vec<&'static Discipline> {
    let mut list: Vec<_> = get().disciplines.values().filter(|d| d.is_starting_choice()).collect();
    list.sort_by(|a, b| a.name.cmp(&b.name));
    list
}

pub fn ability(id: &str) -> Option<&'static Ability> {
    get().abilities.get(id)
}

pub fn discipline(id: &str) -> Option<&'static Discipline> {
    get().disciplines.get(id)
}

/// Any regular mob, from any town.
pub fn mob(id: &str) -> Option<&'static Mob> {
    get().mobs.get(id)
}

/// A town and its dungeon data.
pub fn town_data(id: &str) -> Option<&'static TownData> {
    get().towns.get(id)
}

/// A town by id.
pub fn town(id: &str) -> Option<&'static Town> {
    town_data(id).map(|t| &t.town)
}

/// The menu for location `index` in a town.
pub fn town_menu(town_id: &str, index: usize) -> &'static [Choice] {
    TOWN_MENUS
        .get()
        .and_then(|menus| menus.get(town_id))
        .and_then(|locations| locations.get(index))
        .map_or(&[], Vec::as_slice)
}

/// A trap's counter menu.
pub fn trap_menu(trap_id: &str) -> &'static [Choice] {
    TRAP_MENUS.get().and_then(|menus| menus.get(trap_id)).map_or(&[], Vec::as_slice)
}

/// The treasure table for a code (a mob's treasure_code).
pub fn treasure_table(code: u32) -> Option<&'static TreasureTable> {
    get().treasure.get(&code)
}

impl TownData {
    /// This dungeon's regular mobs.
    pub fn mobs(&'static self) -> impl Iterator<Item = &'static Mob> {
        self.mob_ids.iter().filter_map(|id| mob(id))
    }

    /// Bosses and mini-bosses that can appear on this floor.
    pub fn bosses_for_floor(&'static self, floor: u32) -> impl Iterator<Item = &'static Boss> {
        self.bosses.iter().filter(move |b| b.floor == floor)
    }

    /// The theme for a floor. Floors deeper than every theme reuse the deepest one.
    pub fn theme_for_floor(&'static self, floor: u32) -> Option<&'static Theme> {
        self.themes
            .iter()
            .find(|t| t.covers(floor))
            .or_else(|| self.themes.iter().max_by_key(|t| t.max_floor))
    }

    /// Traps for a floor: those whose level matches it, or the strongest level below it.
    pub fn traps_for_floor(&'static self, floor: u32) -> Vec<&'static Trap> {
        let level = self.traps.iter().map(|t| t.level).filter(|&l| l <= floor).max();
        match level {
            Some(level) => self.traps.iter().filter(|t| t.level == level).collect(),
            None => Vec::new(),
        }
    }

    /// What this town's dungeon can drop: the shared items plus the town's own.
    pub fn drop_pool(&'static self) -> impl Iterator<Item = &'static Item> {
        get().shared_item_ids.iter().chain(&self.item_ids).filter_map(|id| item(id))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn loads_all_game_data() {
        // Another test may have loaded the data first; only a real load error fails.
        if let Err(e) = super::init() {
            assert_eq!(e.to_string(), "game data already initialized");
        }
        assert!(super::discipline("grove_warden").is_some());
        assert!(super::ability("thorn_armor").is_some());
    }
}

#[cfg(test)]
mod mod_tests {
    use super::*;
    use std::fs;
    use std::path::{Path, PathBuf};

    /// A scratch mods folder for one test.
    fn mods_folder(test: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ra-mods-{}-{test}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write(path: PathBuf, text: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    /// Load the real base data plus the mods in `mods`, without touching the global data.
    fn load_with(mods: &Path) -> Result<GameData, String> {
        let sources = sources::sources_from(Path::new("data"), mods);
        let names = sources.iter().skip(1).map(|s| s.name.clone()).collect();
        let raw = load::read_all(&sources).map_err(|e| e.to_string())?;
        build(raw, names).map(|(data, _)| data).map_err(|e| e.to_string())
    }

    const STRONG_BOLT: &str = r#"[{
        "id": "fire_bolt", "name": "Fire Bolt", "codex": "Hotter.", "kind": "attack",
        "cooldown": 30, "effects": [{ "type": "damage", "amount": 9, "damage_type": "Fire" }],
        "use_text": "Whoosh."
    }]"#;

    #[test]
    fn no_mods_loads_the_base_game() {
        let mods = mods_folder("none");
        let data = load_with(&mods).unwrap();
        assert!(data.mods.is_empty() && data.load_notes.is_empty());
        assert!(data.abilities.contains_key("fire_bolt"));
    }

    #[test]
    fn later_mods_replace_by_id_in_folder_order() {
        let mods = mods_folder("replace");
        write(mods.join("10_balance/abilities/bolt.json"), STRONG_BOLT);
        write(mods.join("20_more/abilities/bolt.json"), &STRONG_BOLT.replace("\"amount\": 9", "\"amount\": 12"));
        write(mods.join("_disabled/abilities/bolt.json"), &STRONG_BOLT.replace("\"amount\": 9", "\"amount\": 99"));
        let data = load_with(&mods).unwrap();
        assert_eq!(data.mods, ["mod '10_balance'", "mod '20_more'"]);
        match &data.abilities["fire_bolt"].effects[0].effect {
            crate::items::Effect::Damage { amount, .. } => assert_eq!(*amount, 12),
            e => panic!("{e:?}"),
        }
        assert_eq!(data.load_notes.len(), 2, "{:#?}", data.load_notes);
        assert!(data.load_notes[1].contains("mod '20_more' replaces 'fire_bolt'"));
        // The base game's other abilities are untouched.
        assert!(data.abilities.contains_key("ember_ward"));
    }

    #[test]
    fn mods_add_to_and_replace_parts_of_a_town() {
        let mods = mods_folder("town");
        let rat = fs::read_to_string("data/towns/greyhaven/mobs.json").unwrap();
        let mobs: Vec<serde_json::Value> = serde_json::from_str(&rat).unwrap();
        let mut first = mobs[0].clone();
        let first_id = first["id"].as_str().unwrap().to_string();
        first["max_hits"] = serde_json::json!(99);
        let mut new_mob = mobs[0].clone();
        new_mob["id"] = serde_json::json!("cellar_goblin");
        new_mob["name"] = serde_json::json!("Cellar Goblin");
        write(mods.join("goblins/towns/greyhaven/mobs.json"), &serde_json::to_string(&vec![first, new_mob]).unwrap());

        let data = load_with(&mods).unwrap();
        let town = &data.towns["greyhaven"];
        assert_eq!(data.mobs[&first_id].max_hits, 99);
        assert!(town.mob_ids.contains(&"cellar_goblin".to_string()));
        assert_eq!(town.mob_ids.len(), mobs.len() + 1);
        // town.json itself still comes from the base game.
        assert!(town.folder.contains("data"));
    }

    #[test]
    fn mod_disciplines_can_use_base_abilities() {
        let mods = mods_folder("discipline");
        write(
            mods.join("pyro/disciplines/pyro.json"),
            r#"[{ "id": "pyromancer", "name": "Pyromancer", "codex": "", "abilities": ["fire_bolt", "stone_throw"], "cost": 10 }]"#,
        );
        let data = load_with(&mods).unwrap();
        assert_eq!(data.disciplines["pyromancer"].abilities.len(), 2);
    }

    #[test]
    fn mistakes_name_the_file() {
        // The same id twice in one mod.
        let mods = mods_folder("dup");
        write(mods.join("oops/abilities/a.json"), STRONG_BOLT);
        write(mods.join("oops/abilities/b.json"), STRONG_BOLT);
        let err = load_with(&mods).err().expect("should fail");
        assert!(err.contains("b.json") && err.contains("already used") && err.contains("a.json"), "{err}");

        // A broken entry.
        let mods = mods_folder("broken");
        write(mods.join("oops/abilities/a.json"), &STRONG_BOLT.replace("\"cooldown\": 30,", ""));
        let err = load_with(&mods).err().expect("should fail");
        assert!(err.contains("oops") && err.contains("need a cooldown"), "{err}");

        // A town folder with no town.json anywhere.
        let mods = mods_folder("notown");
        write(mods.join("oops/towns/atlantis/mobs.json"), "[]");
        let err = load_with(&mods).err().expect("should fail");
        assert!(err.contains("atlantis") && err.contains("needs a town.json"), "{err}");

        // A discipline naming an ability nobody has.
        let mods = mods_folder("noability");
        write(
            mods.join("oops/disciplines/d.json"),
            r#"[{ "id": "x", "name": "X", "codex": "", "abilities": ["nope"], "cost": 1 }]"#,
        );
        let err = load_with(&mods).err().expect("should fail");
        assert!(err.contains("d.json") && err.contains("unknown ability 'nope'"), "{err}");
    }
}
