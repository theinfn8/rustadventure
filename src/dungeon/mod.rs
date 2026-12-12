//! A dungeon and a trip into it: the floor's deck of rooms, the themes that
//! describe them, traps, bosses, and the run that ties them together.

mod boss;
mod deck;
mod run;
mod theme;
mod trap;

pub use boss::{Boss, BossKind};
pub use deck::{max_rooms, Deck, RoomEvent};
pub use run::{DungeonRun, RunEnd};
pub use theme::Theme;
pub use trap::{halved, ActiveTrap, CounterResult, Trap, TrapKind, TrapTrigger};