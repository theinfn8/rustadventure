//! Saved characters: one JSON file per character, named by number
//! (char_001.json), so names can be anything and can repeat.
//!
//! Where the files go: a `saves` folder next to the game's `data` folder, if one
//! exists ("portable mode", handy while developing); otherwise the user's data
//! folder (~/.local/share/rustadventure/saves on Linux, AppData\Roaming on
//! Windows, Application Support on macOS).

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::character::{Character, Slot, SlotRow, SLOT_COUNT};

/// Bumped when a change to the save format needs converting old files.
pub const SAVE_VERSION: u32 = 1;
/// Hits restored per minute spent asleep (between Sleep and the next load).
pub const HEAL_PER_MINUTE: u32 = 1;
/// Longest name a character can have.
pub const MAX_NAME_LEN: usize = 24;

const PORTABLE_DIR: &str = "saves";

/// A whole save file.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SaveFile {
    pub version: u32,
    /// Town id the character is in.
    pub town: String,
    /// Location id within that town, where they'll be on loading.
    pub location: String,
    /// Seconds since 1970 (UTC) when the file was written.
    pub saved_at: u64,
    /// Set when the character went to Sleep; resting time heals them on load.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slept_at: Option<u64>,
    pub character: Character,
}

/// The few fields the load list shows. Reading only these skips the rest of the file.
#[derive(Debug, Clone, Deserialize)]
pub struct SaveSummary {
    #[serde(skip)]
    pub id: u32,
    pub town: String,
    pub saved_at: u64,
    #[serde(default)]
    pub slept_at: Option<u64>,
    pub character: SummaryCharacter,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SummaryCharacter {
    pub name: String,
    pub level: u32,
}

impl SaveSummary {
    /// "Chris  level 3 · Greyhaven · 2 hours ago"
    pub fn label(&self) -> String {
        let town = crate::data::town(&self.town).map_or(self.town.as_str(), |t| t.name.as_str());
        let resting = if self.slept_at.is_some() { "asleep" } else { "saved" };
        format!(
            "{}  level {} · {town} · {resting} {}",
            self.character.name,
            self.character.level,
            ago(self.saved_at)
        )
    }
}

// ---- Where saves live ----

static SAVES_DIR: OnceLock<PathBuf> = OnceLock::new();

/// The saves folder, worked out once.
pub fn saves_dir() -> &'static Path {
    SAVES_DIR.get_or_init(|| {
        let portable = crate::data::app_dir().join(PORTABLE_DIR);
        if portable.is_dir() {
            return portable;
        }
        dirs::data_dir()
            .map(|d| d.join("rustadventure").join("saves"))
            .unwrap_or(portable) // no user data folder at all: fall back to local
    })
}

/// Tests point saves at a scratch folder before anything else reads them.
#[cfg(test)]
pub fn use_saves_dir(dir: PathBuf) {
    let _ = SAVES_DIR.set(dir);
}

fn path_for(id: u32) -> PathBuf {
    saves_dir().join(format!("char_{id:03}.json"))
}

/// The number in "char_007.json", if the name has that shape.
fn id_from(path: &Path) -> Option<u32> {
    let stem = path.file_stem()?.to_str()?;
    stem.strip_prefix("char_")?.parse().ok()
}

// ---- Reading and writing ----

/// Every readable save, newest first. Files that don't parse are skipped.
pub fn list() -> Vec<SaveSummary> {
    let Ok(entries) = fs::read_dir(saves_dir()) else { return Vec::new() };
    let mut saves: Vec<SaveSummary> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|ext| ext == "json"))
        .filter_map(|p| {
            let id = id_from(&p)?;
            let text = fs::read_to_string(&p).ok()?;
            let mut summary: SaveSummary = serde_json::from_str(&text).ok()?;
            summary.id = id;
            Some(summary)
        })
        .collect();
    // Newest first; saves from the same second go by number, newest first too.
    saves.sort_by(|a, b| b.saved_at.cmp(&a.saved_at).then(b.id.cmp(&a.id)));
    saves
}

/// The number for a new character: one more than the highest in use.
pub fn next_id() -> u32 {
    let Ok(entries) = fs::read_dir(saves_dir()) else { return 1 };
    entries.filter_map(|e| id_from(&e.ok()?.path())).max().map_or(1, |n| n + 1)
}

pub fn read(id: u32) -> Result<SaveFile, String> {
    let path = path_for(id);
    let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
}

/// Write a save without ever leaving a half-written file: write a temporary
/// file, then rename it over the old one (which replaces it on every OS).
pub fn write(id: u32, save: &SaveFile) -> Result<(), String> {
    let dir = saves_dir();
    fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let path = path_for(id);
    let tmp = path.with_extension("json.tmp");
    let json = serde_json::to_string_pretty(save).map_err(|e| e.to_string())?;
    fs::write(&tmp, json).map_err(|e| format!("{}: {e}", tmp.display()))?;
    fs::rename(&tmp, &path).map_err(|e| format!("{}: {e}", path.display()))
}

pub fn delete(id: u32) -> Result<(), String> {
    let path = path_for(id);
    fs::remove_file(&path).map_err(|e| format!("{}: {e}", path.display()))
}

// ---- Time ----

/// Seconds since 1970 (UTC).
pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// "just now", "5 minutes ago", "3 hours ago", "2 days ago".
pub fn ago(then: u64) -> String {
    let secs = now().saturating_sub(then);
    let (n, unit) = match secs {
        0..60 => return "just now".to_string(),
        60..3600 => (secs / 60, "minute"),
        3600..86400 => (secs / 3600, "hour"),
        _ => (secs / 86400, "day"),
    };
    format!("{n} {unit}{} ago", if n == 1 { "" } else { "s" })
}

/// Hits healed for resting between `slept_at` and now.
pub fn rest_healing(slept_at: u64) -> u32 {
    let minutes = now().saturating_sub(slept_at) / 60;
    u32::try_from(minutes).unwrap_or(u32::MAX).saturating_mul(HEAL_PER_MINUTE)
}

// ---- Checking a loaded character against today's data ----

/// Remove anything the game data no longer has (a mod was removed, an item
/// renamed). Returns a line for each thing removed, for the log.
pub fn drop_missing(c: &mut Character) -> Vec<String> {
    let mut removed = Vec::new();
    let item_known = |id: &str| crate::data::item(id).is_some();

    for inventory in [&mut c.inventory, &mut c.bank] {
        inventory.retain(|entry| {
            let known = item_known(&entry.item_id);
            if !known {
                removed.push(format!("item '{}'", entry.item_id));
            }
            known
        });
    }
    for slot in Slot::ALL {
        let worn = c.gear.get_mut(slot);
        if worn.as_ref().is_some_and(|e| !item_known(&e.item_id)) {
            removed.push(format!("worn item '{}'", worn.take().unwrap().item_id));
        }
    }
    c.disciplines.retain(|id| {
        let known = crate::data::discipline(id).is_some();
        if !known {
            removed.push(format!("discipline '{id}'"));
        }
        known
    });
    c.abilities.retain(|a| {
        let known = crate::data::ability(&a.id).is_some();
        if !known {
            removed.push(format!("ability '{}'", a.id));
        }
        known
    });
    // Empty any slot whose ability is no longer learned.
    for row in [SlotRow::Actions, SlotRow::Wards] {
        for i in 0..SLOT_COUNT {
            let gone = c.slots(row)[i].as_deref().is_some_and(|id| c.learned(id).is_none());
            if gone {
                c.set_slot(row, i, None);
            }
        }
    }
    removed
}
