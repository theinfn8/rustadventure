use serde::de::DeserializeOwned;
use std::collections::HashMap;
use std::error::Error;
use std::fs;
use std::sync::OnceLock;

use crate::boss::Boss;
use crate::deck;
use crate::item::Item;
use crate::mob::Mob;
use crate::theme::Theme;
use crate::treasure::{eligible_items, level_range, Reward, TreasureTable};

pub struct GameData {
    pub items: HashMap<String, Item>,
    pub mobs: HashMap<String, Mob>,
    pub bosses: Vec<Boss>,
    pub themes: Vec<Theme>,
    pub treasure: HashMap<u32, TreasureTable>,
}

static GAME_DATA: OnceLock<GameData> = OnceLock::new();

/// Read a JSON array file into a Vec, with the file name in any error message.
fn load_list<T: DeserializeOwned>(path: &str) -> Result<Vec<T>, Box<dyn Error>> {
    let text = fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    serde_json::from_str(&text).map_err(|e| format!("{path}: {e}").into())
}

/// Turn a Vec into a HashMap keyed by ID, rejecting duplicate IDs.
fn index_by_id<T>(
    list: Vec<T>,
    id: impl Fn(&T) -> &str,
    path: &str,
) -> Result<HashMap<String, T>, Box<dyn Error>> {
    let mut map = HashMap::new();
    for entry in list {
        let key = id(&entry).to_string();
        if map.insert(key.clone(), entry).is_some() {
            return Err(format!("{path}: duplicate id '{key}'").into());
        }
    }
    Ok(map)
}

/// Call once at startup.
pub fn init() -> Result<(), Box<dyn Error>> {
    let item_list = load_list::<Item>("data/items.json")?;
    let items = index_by_id(item_list, |i| &i.id, "data/items.json")?;

    let mob_list = load_list::<Mob>("data/mobs.json")?;
    for m in &mob_list {
        m.validate()?;
    }
    let mobs = index_by_id(mob_list, |m| &m.id, "data/mobs.json")?;

    let bosses = load_list::<Boss>("data/bosses.json")?;
    for b in &bosses {
        b.mob.validate()?;
        if mobs.contains_key(&b.mob.id) {
            return Err(format!("data/bosses.json: '{}' is also in mobs.json", b.mob.id).into());
        }
    }

    let themes = load_list::<Theme>("data/themes.json")?;
    validate_themes(&themes)?;

    let treasure_list = load_list::<TreasureTable>("data/treasure.json")?;
    let mut treasure = HashMap::new();
    for table in treasure_list {
        let code = table.code;
        if treasure.insert(code, table).is_some() {
            return Err(format!("data/treasure.json: duplicate code {code}").into());
        }
    }

    GAME_DATA
        .set(GameData { items, mobs, bosses, themes, treasure })
        .map_err(|_| "game data already initialized")?;

    // These checks look items up through data::item(), so they run after loading.
    validate_treasure()?;
    Ok(())
}

/// Access from anywhere after init().
pub fn get() -> &'static GameData {
    GAME_DATA.get().expect("data::init() was not called")
}

pub fn item(id: &str) -> Option<&'static Item> {
    get().items.get(id)
}

pub fn mob(id: &str) -> Option<&'static Mob> {
    get().mobs.get(id)
}

/// Bosses and mini-bosses that can appear on this floor.
pub fn bosses_for_floor(floor: u32) -> impl Iterator<Item = &'static Boss> {
    get().bosses.iter().filter(move |b| b.floor == floor)
}

/// The treasure table for a code (a mob's treasure_code).
pub fn treasure_table(code: u32) -> Option<&'static TreasureTable> {
    get().treasure.get(&code)
}

/// Every mob and boss must name an existing table, every Fixed reward a real item,
/// and every Item reward must have something to drop at the levels that use it.
fn validate_treasure() -> Result<(), Box<dyn Error>> {
    const PATH: &str = "data/treasure.json";
    let data = get();

    for table in data.treasure.values() {
        for reward in &table.rewards {
            match reward {
                Reward::Gold { per_level_min, per_level_max, .. } if per_level_min > per_level_max => {
                    return Err(format!("{PATH}: code {}: gold per_level_min is above per_level_max", table.code).into());
                }
                Reward::Item { level_offset_min, level_offset_max, .. } if level_offset_min > level_offset_max => {
                    return Err(format!("{PATH}: code {}: level_offset_min is above level_offset_max", table.code).into());
                }
                Reward::Fixed { item_id, .. } if item(item_id).is_none() => {
                    return Err(format!("{PATH}: code {}: unknown item '{item_id}'", table.code).into());
                }
                _ => {}
            }
        }
    }

    // Each mob (and boss) that uses a table: check the table exists and can drop something
    // for that mob's level.
    let sources = data
        .mobs
        .values()
        .chain(data.bosses.iter().map(|b| &b.mob))
        .map(|m| (m.id.as_str(), m.level, m.treasure_code));
    for (id, level, code) in sources {
        let table = data
            .treasure
            .get(&code)
            .ok_or_else(|| format!("{PATH}: mob '{id}' uses treasure_code {code}, which doesn't exist"))?;
        for reward in &table.rewards {
            if let Reward::Item { level_offset_min, level_offset_max, categories, .. } = reward {
                let levels = level_range(level, *level_offset_min, *level_offset_max);
                if eligible_items(levels, categories).is_empty() {
                    return Err(format!(
                        "{PATH}: code {code} has an item reward with nothing to drop for '{id}' (item levels {}-{}, categories {:?})",
                        levels.0, levels.1, categories
                    )
                    .into());
                }
            }
        }
    }
    Ok(())
}

/// The theme for a floor. Floors deeper than every theme reuse the deepest one.
pub fn theme_for_floor(floor: u32) -> Option<&'static Theme> {
    let themes = &get().themes;
    themes
        .iter()
        .find(|t| t.covers(floor))
        .or_else(|| themes.iter().max_by_key(|t| t.max_floor))
}

/// Every floor from 1 to the deepest theme must be covered by exactly one theme,
/// and each theme needs enough descriptions that its floors don't repeat a room.
fn validate_themes(themes: &[Theme]) -> Result<(), Box<dyn Error>> {
    const PATH: &str = "data/themes.json";
    let deepest = themes.iter().map(|t| t.max_floor).max().ok_or(format!("{PATH}: no themes"))?;
    for floor in 1..=deepest {
        let count = themes.iter().filter(|t| t.covers(floor)).count();
        if count != 1 {
            return Err(format!("{PATH}: floor {floor} is covered by {count} themes (needs exactly 1)").into());
        }
    }
    for t in themes {
        if t.min_floor > t.max_floor {
            return Err(format!("{PATH}: '{}' has min_floor above max_floor", t.id).into());
        }
        let needed = deck::max_rooms(t.max_floor) as usize;
        if t.descriptions.len() < needed {
            return Err(format!(
                "{PATH}: '{}' has {} descriptions but floor {} can have {} rooms",
                t.id, t.descriptions.len(), t.max_floor, needed
            )
            .into());
        }
    }
    Ok(())
}