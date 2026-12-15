//! The Guild: raising the character's level.

use crate::app::App;
use crate::character::{level_cost, LevelReward};
use crate::ui::{Popup, PopupKind};

/// Check the XP and gold, then ask where the level's point should go.
pub(super) fn open_raise_level(app: &mut App) {
    let c = &app.character;
    let next = c.level + 1;
    if !c.can_level() {
        app.log.system(format!(
            "The Guild needs to see more of your deeds first. ({}/{} XP for level {next})",
            c.xp,
            c.xp_needed()
        ));
        return;
    }
    let cost = level_cost(c.level);
    if c.gold < cost {
        app.log.system(format!("Raising to level {next} costs {cost} gold. You carry {}.", c.gold));
        return;
    }
    let items = LevelReward::ALL
        .iter()
        .map(|&r| {
            let now = c.reward_value(r);
            format!("{}  {now} → {}", r.name(), now + 1)
        })
        .collect();
    let title = format!("Level {next} ({cost} gold): raise one");
    app.popup = Some(Popup::new(PopupKind::RaiseLevel, title, items));
}

/// Pay and go up a level. Esc on the popup cancels without paying.
pub(super) fn raise_level(app: &mut App, index: usize) {
    let Some(&reward) = LevelReward::ALL.get(index) else { return };
    let c = &mut app.character;
    let cost = level_cost(c.level);
    if !c.can_level() || c.gold < cost {
        return; // checked when the popup opened; nothing can change in between
    }
    c.gold -= cost;
    c.raise_level(reward);
    let line = format!(
        "You pay {cost} gold. The Guild names you level {}! {} rises to {}.",
        c.level,
        reward.name(),
        c.reward_value(reward)
    );
    app.log.loot(line);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{AppLocation, DungeonLocation};
    use crate::combat::Enemy;
    use crate::dungeon::{Deck, DungeonRun, RunEnd};
    use crate::menus::{end_run, handle_key};
    use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    fn press(app: &mut App, code: KeyCode) {
        handle_key(app, KeyEvent::new(code, KeyModifiers::NONE));
    }

    fn last_log(app: &App) -> String {
        app.log.lines().last().map(|l| l.to_string()).unwrap_or_default()
    }

    fn start_run(app: &mut App) {
        let town = crate::data::town_data("greyhaven").unwrap();
        let deck = Deck::generate(town, 1, &mut rand::rng()).unwrap();
        app.run = Some(DungeonRun::new(deck, app.character.total_skills()));
        app.location = AppLocation::Dungeon(DungeonLocation::Exploring);
    }

    /// Defeat a rat (level 1, 10 XP) through the normal defeat path.
    fn kill_rat(app: &mut App) {
        app.active_enemy = Some(Enemy::new(crate::data::mob("dungeon_rat").unwrap()));
        app.location = AppLocation::Dungeon(DungeonLocation::Monster);
        super::super::fight::enemy_defeated(app);
    }

    #[test]
    fn run_xp_is_banked_or_lost() {
        let _ = crate::data::init();
        let mut app = App::new();
        let rat_xp = crate::character::xp_for_kill(crate::data::mob("dungeon_rat").unwrap().level, false);

        // Leaving keeps the run's XP.
        start_run(&mut app);
        kill_rat(&mut app);
        kill_rat(&mut app);
        assert_eq!(app.run.as_ref().unwrap().xp, 2 * rat_xp);
        assert_eq!(app.character.xp, 0);
        end_run(&mut app, RunEnd::Left);
        assert_eq!(app.character.xp, 2 * rat_xp);

        // Dying loses it.
        start_run(&mut app);
        kill_rat(&mut app);
        end_run(&mut app, RunEnd::Died);
        assert_eq!(app.character.xp, 2 * rat_xp);

        // Past the threshold: a warning once, and the extra is wasted on leaving.
        start_run(&mut app);
        for _ in 0..20 {
            kill_rat(&mut app);
        }
        let warnings = app.log.lines().iter().filter(|l| l.to_string().contains("all the dungeon can teach")).count();
        assert_eq!(warnings, 1);
        end_run(&mut app, RunEnd::Left);
        assert_eq!(app.character.xp, 100);
        let lines: Vec<String> = app.log.lines().iter().map(|l| l.to_string()).collect();
        assert!(lines.iter().any(|l| l.contains("went to waste")), "{lines:#?}");
    }

    #[test]
    fn raise_level_at_the_guild() {
        let _ = crate::data::init();
        let mut app = App::new();
        app.character.gold = 5;

        // Square → (G)uild → (R)aise Level without the XP.
        press(&mut app, KeyCode::Char('g'));
        press(&mut app, KeyCode::Char('r'));
        assert!(app.popup.is_none());
        assert!(last_log(&app).contains("0/100 XP for level 2"), "{}", last_log(&app));

        // With the XP but not the gold.
        app.character.xp = 100;
        press(&mut app, KeyCode::Char('r'));
        assert!(last_log(&app).contains("costs 20 gold"));

        // Esc cancels without paying.
        app.character.gold = 50;
        press(&mut app, KeyCode::Char('r'));
        assert_eq!(app.popup.as_ref().unwrap().kind, PopupKind::RaiseLevel);
        press(&mut app, KeyCode::Esc);
        assert_eq!((app.character.level, app.character.gold), (1, 50));

        // Choose Arcana (fourth): pay 20, level 2, +1 Arcana, XP back to 0.
        let arcana = app.character.skills.arcana;
        press(&mut app, KeyCode::Char('r'));
        for _ in 0..3 {
            press(&mut app, KeyCode::Down);
        }
        press(&mut app, KeyCode::Enter);
        let c = &app.character;
        assert_eq!((c.level, c.gold, c.xp, c.skills.arcana), (2, 30, 0, arcana + 1));
        println!("{}", last_log(&app));

        // Rumours moved to U.
        press(&mut app, KeyCode::Char('u'));
        assert!(last_log(&app).contains("rumours"));
    }
}
