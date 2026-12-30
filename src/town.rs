use serde::Deserialize;

use crate::abilities::TrainerOffer;

/// Bank services a town choice can open.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BankService {
    DepositGold,
    WithdrawGold,
    StoreItem,
    RetrieveItem,
    EquipGear,
    UnequipGear,
}

/// Trainer services a town choice can open.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrainerService {
    /// Buy access to a discipline.
    Disciplines,
    /// Learn new abilities and train ranks.
    AbilityRanks,
    /// Choose the abilities in the action slots (keys 1-4).
    SetActions,
    /// Choose the abilities in the ward slots (keys 5-8).
    SetWards,
}

/// The standard things a town menu choice can do. Anything a town builder needs
/// that isn't on this list is new code; everything on it is just data.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum TownAction {
    /// Walk to another location in this town, by its id.
    GoTo { location: String },
    /// Flavor text only (placeholder for shops, rumours, etc.).
    Message { text: String },
    /// Head to the dungeon entrance.
    EnterDungeon,
    Bank { service: BankService },
    Trainer { service: TrainerService },
    /// Save and go to sleep, back to the title screen. Resting heals on the next load.
    Sleep,
    /// Raise the character's level, if they have the XP and gold.
    RaiseLevel,
    /// Toggle god mode (testing aid).
    Pray,
    /// Go to another town, by its id.
    Travel { town: String },
    Quit,
}

/// One entry in a location's menu.
#[derive(Debug, Clone, Deserialize)]
pub struct TownChoice {
    /// The hotkey, e.g. "g". Shift+key works too.
    pub key: char,
    /// Hint bar text, e.g. "(G)uild".
    pub label: String,
    pub action: TownAction,
}

/// A place in town: the square, a shop, the temple...
#[derive(Debug, Clone, Deserialize)]
pub struct TownSpot {
    pub id: String,
    /// Used in messages: "You enter the {name}."
    pub name: String,
    /// Shown when the player arrives.
    #[serde(default)]
    pub description: Option<String>,
    pub choices: Vec<TownChoice>,
}

fn first() -> u32 {
    1
}

/// The town's dungeon: what it's called and how it starts.
#[derive(Debug, Clone, Deserialize)]
pub struct DungeonInfo {
    /// Used in messages: "You enter the {name}."
    pub name: String,
    /// Shown when the player arrives at the entrance.
    pub entrance: String,
    /// The floor a new visitor starts on. Floor numbers set difficulty, so a
    /// dangerous dungeon can start at, say, 20.
    #[serde(default = "first")]
    pub first_floor: u32,
    /// Characters below this level get a warning at the entrance (they can still go in).
    #[serde(default = "first")]
    pub recommended_level: u32,
    /// Custom warning text. Without it, a plain warning naming the level is shown.
    #[serde(default)]
    pub warning: Option<String>,
}

impl DungeonInfo {
    /// Floor number as the player sees it: the first floor is always "Floor 1".
    pub fn display_floor(&self, floor: u32) -> u32 {
        floor.saturating_sub(self.first_floor) + 1
    }
}

/// A town, loaded from data/towns/<id>/town.json.
#[derive(Debug, Clone, Deserialize)]
pub struct Town {
    pub id: String,
    pub name: String,
    /// Where the player arrives, and where "back to town" leads.
    pub start: String,
    /// Where the player wakes up after dying.
    pub wake: String,
    /// Shown when the player wakes up there.
    pub wake_text: String,
    pub dungeon: DungeonInfo,
    pub locations: Vec<TownSpot>,
    /// The disciplines this town's trainer teaches, and how far.
    #[serde(default)]
    pub trainer: Vec<TrainerOffer>,
}

impl Town {
    /// Position of a location in `locations`, by id.
    pub fn index_of(&self, id: &str) -> Option<usize> {
        self.locations.iter().position(|spot| spot.id == id)
    }

    pub fn start_index(&self) -> usize {
        self.index_of(&self.start).expect("validated at load")
    }

    /// The start location as an AppLocation.
    pub fn start_index_location(&self) -> crate::app::AppLocation {
        crate::app::AppLocation::Town(self.start_index())
    }

    pub fn wake_index(&self) -> usize {
        self.index_of(&self.wake).expect("validated at load")
    }
}