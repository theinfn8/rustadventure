mod data;
mod app;
mod menus;
mod mob;
mod enemy;
mod skill;
mod item;
mod character;
mod inventory;
mod popup;
mod boss;
mod theme;
mod deck;
mod combat;
mod dungeon_run;
mod treasure;
mod town;
mod log;
mod trap;

use crate::app::App;


fn main() -> Result<std::io::Result<()>, Box<dyn std::error::Error>> {
    data::init()?;
    Ok(ratatui::run(|terminal| App::new().run(terminal)))
}
