//! Abilities and the disciplines that group them: the read-only data, loaded
//! from data/abilities/ and data/disciplines/, and its validation.

mod ability;
mod condition;
mod discipline;

pub use ability::{Ability, AbilityKind, ScaledEffect, SkillCost, MIN_COOLDOWN};
pub use condition::Condition;
pub use discipline::{validate_trainer, Discipline, TrainerOffer};

use std::collections::{HashMap, HashSet};
use std::error::Error;
use std::fs;
use std::path::Path;

use serde::de::DeserializeOwned;

pub const ABILITIES_DIR: &str = "data/abilities";
pub const DISCIPLINES_DIR: &str = "data/disciplines";

/// Everything loaded from the two folders.
#[derive(Debug, Default)]
pub struct AbilityData {
    pub abilities: HashMap<String, Ability>,
    pub disciplines: HashMap<String, Discipline>,
}

/// Loads and checks both folders. `known_tags` is every item tag, lowercase,
/// so requirement tags can be checked against real items.
pub fn load_all(known_tags: &HashSet<String>) -> Result<AbilityData, Box<dyn Error>> {
    let mut abilities = HashMap::new();
    for (path, list) in load_dir::<Ability>(ABILITIES_DIR)? {
        for ability in list {
            ability.validate(known_tags).map_err(|e| format!("{path}: {e}"))?;
            insert_unique(&mut abilities, ability.id.clone(), (path.clone(), ability))?;
        }
    }
    let abilities: HashMap<String, Ability> =
        abilities.into_iter().map(|(id, (_, a))| (id, a)).collect();

    let mut disciplines = HashMap::new();
    for (path, list) in load_dir::<Discipline>(DISCIPLINES_DIR)? {
        for discipline in list {
            discipline.validate(&abilities).map_err(|e| format!("{path}: {e}"))?;
            insert_unique(&mut disciplines, discipline.id.clone(), (path.clone(), discipline))?;
        }
    }
    let disciplines = disciplines.into_iter().map(|(id, (_, d))| (id, d)).collect();

    Ok(AbilityData { abilities, disciplines })
}

/// Adds an entry, or fails naming both files when the id is already taken.
fn insert_unique<T>(
    map: &mut HashMap<String, (String, T)>,
    id: String,
    entry: (String, T),
) -> Result<(), Box<dyn Error>> {
    if let Some((first, _)) = map.get(&id) {
        return Err(format!("{}: id '{id}' is already used in {first}", entry.0).into());
    }
    map.insert(id, entry);
    Ok(())
}

/// Every .json file in a folder, each holding a list, in file-name order.
/// A missing folder counts as empty, so the game still runs without abilities.
fn load_dir<T: DeserializeOwned>(dir: &str) -> Result<Vec<(String, Vec<T>)>, Box<dyn Error>> {
    if !Path::new(dir).is_dir() {
        return Ok(Vec::new());
    }
    let mut paths: Vec<_> = fs::read_dir(dir)
        .map_err(|e| format!("{dir}: {e}"))?
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|ext| ext == "json"))
        .collect();
    paths.sort();

    let mut out = Vec::new();
    for path in paths {
        let name = path.to_string_lossy().into_owned();
        let text = fs::read_to_string(&path).map_err(|e| format!("{name}: {e}"))?;
        let list: Vec<T> = serde_json::from_str(&text).map_err(|e| format!("{name}: {e}"))?;
        out.push((name, list));
    }
    Ok(out)
}