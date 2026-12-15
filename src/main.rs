mod data;
mod app;
mod menus;
mod items;
mod character;
mod combat;
mod town;
mod dungeon;
mod ui;
mod abilities;

use crate::app::App;


fn main() -> Result<std::io::Result<()>, Box<dyn std::error::Error>> {
    data::init()?;
    Ok(ratatui::run(|terminal| App::new().run(terminal)))
}
