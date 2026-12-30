use serde::de::DeserializeOwned;
use std::collections::{HashMap, HashSet};
use std::error::Error;
use std::fs;
use std::path::Path;
use std::sync::OnceLock;

use crate::abilities::{self, Ability, Discipline};
use crate::combat::Mob;
use crate::dungeon::{max_rooms, Boss, Theme, Trap};
use crate::items::{eligible_items, level_range, Item, Rarity, Reward, TreasureTable};
use crate::menus::{build_town_menu, build_trap_menu, Choice, GLOBAL_KEYS};
use crate::town::{Town, TownAction};

/// Shared data, used by every town.
const SHARED_ITEMS: &str = "data/items.json";
const TREASURE: &str = "data/treasure.json";
const INTRO: &str = "data/intro.json";
/// One folder per town: town.json, items.json (optional), mobs.json, bosses.json, themes.json.
const TOWNS_DIR: &str = "data/towns";

/// The town a new game starts in.
pub const START_TOWN: &str = "greyhaven";

/// Shared items can't be this rare or rarer: rare finds belong to a town.
const MAX_SHARED_RARITY: Rarity = Rarity::Uncommon;

/// The title screen's words (data/intro.json). Every field is optional.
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

/// Everything loaded from the data folder.
pub struct GameData {
    /// The title screen's words.
    pub intro: Intro,
    /// Every item from every file, so any item ID resolves anywhere.
    pub items: HashMap<String, Item>,
    /// IDs of the shared items (data/items.json), which every town's dungeon can drop.
    pub shared_item_ids: Vec<String>,
    /// Every regular mob from every town, by ID.
    pub mobs: HashMap<String, Mob>,
    pub treasure: HashMap<u32, TreasureTable>,
    pub towns: HashMap<String, TownData>,
    /// Every ability (data/abilities/*.json), by ID.
    pub abilities: HashMap<String, Ability>,
    /// Every discipline (data/disciplines/*.json), by ID.
    pub disciplines: HashMap<String, Discipline>,
}

/// One town and its dungeon.
pub struct TownData {
    pub town: Town,
    /// Folder it was loaded from, for error messages.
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

/// Read a JSON file into any type, with the file name in any error message.
fn load<T: DeserializeOwned>(path: &str) -> Result<T, Box<dyn Error>> {
    let text = fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    serde_json::from_str(&text).map_err(|e| format!("{path}: {e}").into())
}

/// Add entries to a map by ID, rejecting an ID that's already there (from any file).
fn add_unique<T>(
    map: &mut HashMap<String, T>,
    list: Vec<T>,
    id: impl Fn(&T) -> &str,
    path: &str,
) -> Result<Vec<String>, Box<dyn Error>> {
    let mut added = Vec::new();
    for entry in list {
        let key = id(&entry).to_string();
        if map.contains_key(&key) {
            return Err(format!("{path}: id '{key}' is already used by another entry or file").into());
        }
        map.insert(key.clone(), entry);
        added.push(key);
    }
    Ok(added)
}

/// Call once at startup.
pub fn init() -> Result<(), Box<dyn Error>> {
    let mut items = HashMap::new();
    let mut mobs = HashMap::new();

    // Shared items.
    let shared: Vec<Item> = load(SHARED_ITEMS)?;
    for item in &shared {
        item.validate().map_err(|e| format!("{SHARED_ITEMS}: {e}"))?;
        if item.rarity > MAX_SHARED_RARITY && item.can_drop() {
            return Err(format!(
                "{SHARED_ITEMS}: '{}' is {:?}; rare and legendary items belong in a town's items.json",
                item.id, item.rarity
            )
            .into());
        }
    }
    let shared_item_ids = add_unique(&mut items, shared, |i| &i.id, SHARED_ITEMS)?;

    // Every town folder.
    let mut towns = HashMap::new();
    let folders = fs::read_dir(TOWNS_DIR).map_err(|e| format!("{TOWNS_DIR}: {e}"))?;
    for folder in folders {
        let folder = folder?.path();
        if !folder.join("town.json").is_file() {
            continue;
        }
        let data = load_town(&folder, &mut items, &mut mobs)?;
        if towns.contains_key(&data.town.id) {
            return Err(format!("{}: another town also uses the id '{}'", data.folder, data.town.id).into());
        }
        towns.insert(data.town.id.clone(), data);
    }
    if !towns.contains_key(START_TOWN) {
        return Err(format!("{TOWNS_DIR}: no town with the id '{START_TOWN}'").into());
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

    // Treasure tables (shared).
    let mut treasure = HashMap::new();
    for table in load::<Vec<TreasureTable>>(TREASURE)? {
        let code = table.code;
        if treasure.insert(code, table).is_some() {
            return Err(format!("{TREASURE}: duplicate code {code}").into());
        }
    }

    // Abilities and disciplines. After every item is loaded, so the tags in
    // ability requirements can be checked against real items.
    let known_tags: HashSet<String> = items
        .values()
        .flat_map(|i| i.all_tags().into_iter().map(str::to_lowercase))
        .collect();
    let abilities::AbilityData { abilities, disciplines } = abilities::load_all(&known_tags)?;
    for data in towns.values() {
        abilities::validate_trainer(&data.town.trainer, &disciplines)
            .map_err(|e| format!("{}/town.json: {e}", data.folder))?;
    }

    let intro: Intro = if Path::new(INTRO).is_file() { load(INTRO)? } else { Intro::default() };

    GAME_DATA
        .set(GameData { intro, items, shared_item_ids, mobs, treasure, towns, abilities, disciplines })
        .map_err(|_| "game data already initialized")?;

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
    validate_treasure()?;
    Ok(())
}

/// Load one town folder. Its items and mobs are also added to the global lookups.
fn load_town(
    folder: &Path,
    items: &mut HashMap<String, Item>,
    mobs: &mut HashMap<String, Mob>,
) -> Result<TownData, Box<dyn Error>> {
    let path = |file: &str| folder.join(file).to_string_lossy().into_owned();
    let folder_name = folder.to_string_lossy().into_owned();

    let town_path = path("town.json");
    let town: Town = load(&town_path)?;
    validate_town(&town, &town_path)?;

    // A town doesn't need unique items.
    let items_path = path("items.json");
    let town_items: Vec<Item> =
        if Path::new(&items_path).is_file() { load(&items_path)? } else { Vec::new() };
    for item in &town_items {
        item.validate().map_err(|e| format!("{items_path}: {e}"))?;
    }
    let item_ids = add_unique(items, town_items, |i| &i.id, &items_path)?;

    let mobs_path = path("mobs.json");
    let mob_list: Vec<Mob> = load(&mobs_path)?;
    for m in &mob_list {
        m.validate().map_err(|e| format!("{mobs_path}: {e}"))?;
    }
    let mob_ids = add_unique(mobs, mob_list, |m| &m.id, &mobs_path)?;

    let bosses_path = path("bosses.json");
    let bosses: Vec<Boss> = load(&bosses_path)?;
    for b in &bosses {
        b.mob.validate().map_err(|e| format!("{bosses_path}: {e}"))?;
        if mobs.contains_key(&b.mob.id) {
            return Err(format!("{bosses_path}: '{}' is also a regular mob", b.mob.id).into());
        }
    }

    let themes_path = path("themes.json");
    let themes: Vec<Theme> = load(&themes_path)?;
    validate_themes(&themes, &themes_path)?;

    // A dungeon doesn't need traps; without them, trap rooms are simply empty.
    let traps_path = path("traps.json");
    let traps: Vec<Trap> =
        if Path::new(&traps_path).is_file() { load(&traps_path)? } else { Vec::new() };
    let mut trap_ids = HashSet::new();
    for trap in &traps {
        trap.validate().map_err(|e| format!("{traps_path}: {e}"))?;
        if !trap_ids.insert(trap.id.as_str()) {
            return Err(format!("{traps_path}: two traps use the id '{}'", trap.id).into());
        }
    }

    Ok(TownData { town, folder: folder_name, item_ids, mob_ids, bosses, themes, traps })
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

// ---- Checks ----

/// Check what the compiler used to: every location a choice leads to exists,
/// and no two choices in a location share a key.
fn validate_town(town: &Town, path: &str) -> Result<(), Box<dyn Error>> {
    let mut ids = HashSet::new();
    for spot in &town.locations {
        if !ids.insert(spot.id.as_str()) {
            return Err(format!("{path}: two locations use the id '{}'", spot.id).into());
        }
    }
    for (field, id) in [("start", &town.start), ("wake", &town.wake)] {
        if town.index_of(id).is_none() {
            return Err(format!("{path}: {field} location '{id}' doesn't exist").into());
        }
    }
    for spot in &town.locations {
        let mut keys = HashSet::new();
        for choice in &spot.choices {
            let key = choice.key.to_ascii_lowercase();
            if !keys.insert(key) {
                return Err(format!("{path}: '{}' uses the key '{key}' twice", spot.id).into());
            }
            if GLOBAL_KEYS.contains(&key) {
                return Err(format!("{path}: '{}' uses '{key}', which is reserved", spot.id).into());
            }
            if let TownAction::GoTo { location } = &choice.action {
                if town.index_of(location).is_none() {
                    return Err(format!(
                        "{path}: '{}' has a choice leading to '{location}', which doesn't exist",
                        spot.id
                    )
                    .into());
                }
            }
        }
    }
    Ok(())
}

/// Every floor from the first theme's to the deepest must be covered by exactly one theme,
/// and each theme needs enough descriptions that its floors don't repeat a room.
fn validate_themes(themes: &[Theme], path: &str) -> Result<(), Box<dyn Error>> {
    let first = themes.iter().map(|t| t.min_floor).min().ok_or(format!("{path}: no themes"))?;
    let deepest = themes.iter().map(|t| t.max_floor).max().unwrap_or(first);
    for floor in first..=deepest {
        let count = themes.iter().filter(|t| t.covers(floor)).count();
        if count != 1 {
            return Err(format!("{path}: floor {floor} is covered by {count} themes (needs exactly 1)").into());
        }
    }
    for t in themes {
        if t.min_floor > t.max_floor {
            return Err(format!("{path}: '{}' has min_floor above max_floor", t.id).into());
        }
        let needed = max_rooms(t.max_floor) as usize;
        if t.descriptions.len() < needed {
            return Err(format!(
                "{path}: '{}' has {} descriptions but floor {} can have {} rooms",
                t.id, t.descriptions.len(), t.max_floor, needed
            )
            .into());
        }
    }
    Ok(())
}

/// Every table's ranges must make sense and its Fixed items exist. Then, town by town:
/// every mob and boss must use an existing table, and every Item reward must have
/// something in that town's drop pool at the mob's level.
fn validate_treasure() -> Result<(), Box<dyn Error>> {
    let data = get();

    for table in data.treasure.values() {
        for reward in &table.rewards {
            match reward {
                Reward::Gold { per_level_min, per_level_max, .. } if per_level_min > per_level_max => {
                    return Err(format!("{TREASURE}: code {}: gold per_level_min is above per_level_max", table.code).into());
                }
                Reward::Item { level_offset_min, level_offset_max, .. } if level_offset_min > level_offset_max => {
                    return Err(format!("{TREASURE}: code {}: level_offset_min is above level_offset_max", table.code).into());
                }
                Reward::Fixed { item_id, .. } if item(item_id).is_none() => {
                    return Err(format!("{TREASURE}: code {}: unknown item '{item_id}'", table.code).into());
                }
                _ => {}
            }
        }
    }

    for town in data.towns.values() {
        for trap in &town.traps {
            if let Some(t) = &trap.treasure {
                if !data.treasure.contains_key(&t.code) {
                    return Err(format!(
                        "{}: trap '{}' guards treasure_code {}, which doesn't exist",
                        town.folder, trap.id, t.code
                    )
                    .into());
                }
            }
        }
        let sources = town.mobs().chain(town.bosses.iter().map(|b| &b.mob));
        for m in sources {
            let code = m.treasure_code;
            let table = data.treasure.get(&code).ok_or_else(|| {
                format!("{}: mob '{}' uses treasure_code {code}, which doesn't exist", town.folder, m.id)
            })?;
            for reward in &table.rewards {
                if let Reward::Item { level_offset_min, level_offset_max, categories, .. } = reward {
                    let levels = level_range(m.level, *level_offset_min, *level_offset_max);
                    if eligible_items(town, levels, categories).is_empty() {
                        return Err(format!(
                            "{}: treasure code {code} has an item reward with nothing in this town's drops for '{}' (item levels {}-{}, categories {:?})",
                            town.folder, m.id, levels.0, levels.1, categories
                        )
                        .into());
                    }
                }
            }
        }
    }
    Ok(())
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
