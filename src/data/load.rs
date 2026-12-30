//! Reading every source into one merged set of entries, before any checks.
//! Every file is optional here; what the game needs is checked afterwards.

use std::collections::HashMap;
use std::error::Error;
use std::fs;
use std::path::Path;

use serde::de::DeserializeOwned;

use super::layer::{Entry, Layer};
use super::sources::Source;
use super::Intro;
use crate::abilities::{Ability, Discipline};
use crate::combat::Mob;
use crate::dungeon::{Boss, Theme, Trap};
use crate::items::{Item, TreasureTable};
use crate::town::Town;

/// Everything read from every source, merged by id but not yet checked.
#[derive(Default)]
pub struct Raw {
    pub intro: Option<Entry<Intro>>,
    pub shared_items: Layer<String, Item>,
    pub treasure: Layer<u32, TreasureTable>,
    pub abilities: Layer<String, Ability>,
    pub disciplines: Layer<String, Discipline>,
    /// By town folder name.
    pub towns: HashMap<String, RawTown>,
    /// Town folder names, in the order first seen.
    pub town_order: Vec<String>,
    /// One line per entry a mod replaced.
    pub notes: Vec<String>,
}

/// One town's files, merged across sources.
#[derive(Default)]
pub struct RawTown {
    /// town.json, replaced as a whole by a later source.
    pub town: Option<Entry<Town>>,
    pub items: Layer<String, Item>,
    pub mobs: Layer<String, Mob>,
    pub bosses: Layer<String, Boss>,
    pub themes: Layer<String, Theme>,
    pub traps: Layer<String, Trap>,
    /// Every folder that added to this town, for messages.
    pub folders: Vec<String>,
}

pub fn read_all(sources: &[Source]) -> Result<Raw, Box<dyn Error>> {
    let mut raw = Raw::default();
    for source in sources {
        read_source(source, &mut raw)?;
    }
    Ok(raw)
}

fn read_source(source: &Source, raw: &mut Raw) -> Result<(), Box<dyn Error>> {
    let notes = &mut raw.notes;

    if let Some((intro, file)) = read_optional::<Intro>(source, "intro.json")? {
        if let Some(old) = &raw.intro {
            notes.push(format!("{} replaces the title screen from {}", source.name, old.file));
        }
        raw.intro = Some(Entry { value: intro, file, source: source.index });
    }
    if let Some((items, file)) = read_optional::<Vec<Item>>(source, "items.json")? {
        for item in items {
            raw.shared_items.add(item.id.clone(), item, &file, source, notes)?;
        }
    }
    if let Some((tables, file)) = read_optional::<Vec<TreasureTable>>(source, "treasure.json")? {
        for table in tables {
            raw.treasure.add(table.code, table, &file, source, notes)?;
        }
    }
    for (file, abilities) in read_folder::<Ability>(source, "abilities")? {
        for ability in abilities {
            raw.abilities.add(ability.id.clone(), ability, &file, source, notes)?;
        }
    }
    for (file, disciplines) in read_folder::<Discipline>(source, "disciplines")? {
        for discipline in disciplines {
            raw.disciplines.add(discipline.id.clone(), discipline, &file, source, notes)?;
        }
    }

    // Towns: one folder each. A later source can add to a town or replace parts of it.
    let towns_dir = source.dir.join("towns");
    let Ok(entries) = fs::read_dir(&towns_dir) else { return Ok(()) };
    let mut folders: Vec<_> = entries.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.is_dir()).collect();
    folders.sort();
    for folder in folders {
        let name = folder.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let town_source = Source { dir: folder.clone(), ..source.clone() };
        if !raw.towns.contains_key(&name) {
            raw.town_order.push(name.clone());
        }
        let town = raw.towns.entry(name).or_default();
        read_town(&town_source, town, notes)?;
        town.folders.push(folder.to_string_lossy().into_owned());
    }
    Ok(())
}

fn read_town(source: &Source, town: &mut RawTown, notes: &mut Vec<String>) -> Result<(), Box<dyn Error>> {
    if let Some((value, file)) = read_optional::<Town>(source, "town.json")? {
        if let Some(old) = &town.town {
            notes.push(format!("{} replaces town '{}' from {}", source.name, value.id, old.file));
        }
        town.town = Some(Entry { value, file, source: source.index });
    }
    if let Some((list, file)) = read_optional::<Vec<Item>>(source, "items.json")? {
        for v in list {
            town.items.add(v.id.clone(), v, &file, source, notes)?;
        }
    }
    if let Some((list, file)) = read_optional::<Vec<Mob>>(source, "mobs.json")? {
        for v in list {
            town.mobs.add(v.id.clone(), v, &file, source, notes)?;
        }
    }
    if let Some((list, file)) = read_optional::<Vec<Boss>>(source, "bosses.json")? {
        for v in list {
            town.bosses.add(v.mob.id.clone(), v, &file, source, notes)?;
        }
    }
    if let Some((list, file)) = read_optional::<Vec<Theme>>(source, "themes.json")? {
        for v in list {
            town.themes.add(v.id.clone(), v, &file, source, notes)?;
        }
    }
    if let Some((list, file)) = read_optional::<Vec<Trap>>(source, "traps.json")? {
        for v in list {
            town.traps.add(v.id.clone(), v, &file, source, notes)?;
        }
    }
    Ok(())
}

/// Read a file from a source if it's there.
fn read_optional<T: DeserializeOwned>(source: &Source, relative: &str) -> Result<Option<(T, String)>, Box<dyn Error>> {
    let (path, shown) = source.file(relative);
    if !path.is_file() {
        return Ok(None);
    }
    Ok(Some((read_json(&path, &shown)?, shown)))
}

/// Every .json file in a folder of a source, each holding a list, in file-name order.
fn read_folder<T: DeserializeOwned>(source: &Source, relative: &str) -> Result<Vec<(String, Vec<T>)>, Box<dyn Error>> {
    let dir = source.dir.join(relative);
    let Ok(entries) = fs::read_dir(&dir) else { return Ok(Vec::new()) };
    let mut paths: Vec<_> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|ext| ext == "json"))
        .collect();
    paths.sort();
    paths
        .into_iter()
        .map(|path| {
            let shown = path.to_string_lossy().into_owned();
            Ok((shown.clone(), read_json(&path, &shown)?))
        })
        .collect()
}

fn read_json<T: DeserializeOwned>(path: &Path, shown: &str) -> Result<T, Box<dyn Error>> {
    let text = fs::read_to_string(path).map_err(|e| format!("{shown}: {e}"))?;
    serde_json::from_str(&text).map_err(|e| format!("{shown}: {e}").into())
}

/// Collect a layer into a map by id, keeping each entry's file for messages.
pub fn into_map<T>(layer: Layer<String, T>) -> (HashMap<String, T>, HashMap<String, String>) {
    let mut values = HashMap::new();
    let mut files = HashMap::new();
    for (id, entry) in layer.into_entries() {
        files.insert(id.clone(), entry.file);
        values.insert(id, entry.value);
    }
    (values, files)
}
