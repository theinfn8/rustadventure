//! Where game data comes from: the base game's data folder, then each mod.
//!
//! The base data folder is found next to the executable, or failing that in the
//! folder the game was started from (which is where it is during development).
//! Mods are folders inside a `mods` folder: one next to the data folder if it
//! exists (portable mode), otherwise in the user's data folder
//! (~/.local/share/rustadventure/mods, AppData\Roaming\rustadventure\mods, ...).
//! A mod has the same layout as the data folder, and any part of it is optional.
//! Mods load in alphabetical order of their folder names; a folder whose name
//! starts with '_' or '.' is skipped, so "_example" is a switched-off mod.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// One place data is read from.
#[derive(Debug, Clone)]
pub struct Source {
    /// Position in load order: 0 is the base game.
    pub index: usize,
    /// For messages: "the base game" or "mod 'balance'".
    pub name: String,
    pub dir: PathBuf,
}

impl Source {
    /// A file in this source, as a path and as text for messages.
    pub fn file(&self, relative: &str) -> (PathBuf, String) {
        let path = self.dir.join(relative);
        let shown = path.to_string_lossy().into_owned();
        (path, shown)
    }
}

const DATA_DIR: &str = "data";
const MODS_DIR: &str = "mods";

static APP_DIR: OnceLock<PathBuf> = OnceLock::new();

/// The folder holding the base `data` folder: next to the executable if the
/// data is there, otherwise the folder the game was started from.
pub fn app_dir() -> &'static Path {
    APP_DIR.get_or_init(|| {
        let beside_exe = std::env::current_exe().ok().and_then(|exe| exe.parent().map(Path::to_path_buf));
        match beside_exe {
            Some(dir) if dir.join(DATA_DIR).is_dir() => dir,
            _ => PathBuf::from("."),
        }
    })
}

/// The mods folder: portable (next to the data folder) if it exists, otherwise
/// the user's data folder. It may not exist at all, which just means no mods.
pub fn mods_dir() -> PathBuf {
    let portable = app_dir().join(MODS_DIR);
    if portable.is_dir() {
        return portable;
    }
    dirs::data_dir().map(|d| d.join("rustadventure").join(MODS_DIR)).unwrap_or(portable)
}

/// The base game first, then every enabled mod in alphabetical order.
pub fn sources() -> Vec<Source> {
    sources_from(&app_dir().join(DATA_DIR), &mods_dir())
}

/// The base data folder, then every enabled mod folder in `mods`, by name.
pub fn sources_from(base: &Path, mods_dir: &Path) -> Vec<Source> {
    let mut sources = vec![Source { index: 0, name: "the base game".into(), dir: base.to_path_buf() }];
    let mut mods: Vec<PathBuf> = std::fs::read_dir(mods_dir)
        .map(|entries| entries.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.is_dir()).collect())
        .unwrap_or_default();
    mods.sort();
    for dir in mods {
        let name = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if name.starts_with('_') || name.starts_with('.') {
            continue;
        }
        let index = sources.len();
        sources.push(Source { index, name: format!("mod '{name}'"), dir });
    }
    sources
}
