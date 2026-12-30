//! Checks that need more than one entry: a town's menus, a dungeon's themes,
//! and treasure tables against every town's drops.

use std::collections::{HashMap, HashSet};
use std::error::Error;

use super::{get, item};
use crate::dungeon::{max_rooms, Theme};
use crate::items::{eligible_items, level_range, Reward};
use crate::menus::GLOBAL_KEYS;
use crate::town::{Town, TownAction};


/// Check what the compiler used to: every location a choice leads to exists,
/// and no two choices in a location share a key.
pub(super) fn validate_town(town: &Town, path: &str) -> Result<(), Box<dyn Error>> {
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
pub(super) fn validate_themes(themes: &[Theme], path: &str) -> Result<(), Box<dyn Error>> {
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
pub(super) fn validate_treasure(files: &HashMap<u32, String>) -> Result<(), Box<dyn Error>> {
    let data = get();

    for table in data.treasure.values() {
        for reward in &table.rewards {
            match reward {
                Reward::Gold { per_level_min, per_level_max, .. } if per_level_min > per_level_max => {
                    return Err(format!("{}: code {}: gold per_level_min is above per_level_max", files[&table.code], table.code).into());
                }
                Reward::Item { level_offset_min, level_offset_max, .. } if level_offset_min > level_offset_max => {
                    return Err(format!("{}: code {}: level_offset_min is above level_offset_max", files[&table.code], table.code).into());
                }
                Reward::Fixed { item_id, .. } if item(item_id).is_none() => {
                    return Err(format!("{}: code {}: unknown item '{item_id}'", files[&table.code], table.code).into());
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
