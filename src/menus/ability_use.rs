//! Using abilities: the slot keys (1-8), the Ability Book, and wards reacting
//! when the player is hit.

use crate::abilities::{Ability, AbilityKind, SkillCost};
use crate::app::{App, AppLocation, DungeonLocation};
use crate::character::{LearnedAbility, SlotRow};
use crate::combat::{Damage, DamageType, Status};
use crate::items::Effect;
use crate::ui::{Popup, PopupKind};

use super::*;

// ---- Slot keys ----

/// Keys 1-4 use an action, 5-8 turn a ward on or off.
pub(super) fn use_slot(app: &mut App, row: SlotRow, index: usize) {
    let key = row.first_key() + index;
    let Some(id) = app.character.slots(row)[index].clone() else {
        app.log.system(format!("Slot {key} is empty. Abilities are slotted at a trainer."));
        return;
    };
    activate(app, &id);
}

/// Use an ability by id, from a slot key or the Ability Book.
fn activate(app: &mut App, id: &str) {
    let Some(learned) = app.character.learned(id) else { return };
    let ability = learned.template();
    let rank = learned.rank;
    let name = learned.display_name();

    if app.run.is_none() {
        app.log.system("Abilities can only be used in the dungeon.");
        return;
    }
    if let Some(unmet) = ability.requirements.iter().find(|r| !r.met_by(&app.character.gear)) {
        app.log.system(format!("{name} won't work with your gear. {}.", unmet.describe()));
        return;
    }
    match ability.kind {
        AbilityKind::Defense => toggle_ward(app, ability, &name),
        AbilityKind::Attack | AbilityKind::Misc => use_action(app, ability, rank, &name),
    }
}

fn use_action(app: &mut App, ability: &'static Ability, rank: u32, name: &str) {
    let in_fight = app.location == AppLocation::Dungeon(DungeonLocation::Monster)
        && app.active_enemy.is_some();
    if ability.kind == AbilityKind::Attack && !in_fight {
        app.log.system(format!("There's nothing to use {name} on."));
        return;
    }
    // Still recovering from the last attack or ability: ignore, like the attack key.
    if app.attack_cooldown > 0 {
        return;
    }
    if !pay(app, &ability.cost, name) {
        return;
    }

    let cooldown = ability.cooldown_at(rank).unwrap_or(0);
    app.attack_cooldown = cooldown;
    app.attack_cooldown_max = cooldown;

    let effects = ability.effects_at(rank);
    let target = app.active_enemy.as_ref().map(|e| e.name().to_string());
    app.log.log(use_text(ability, target.as_deref()));

    // Damage effects land together as one hit, like the basic attack.
    let mut damage: Vec<Damage> = effects
        .iter()
        .filter_map(|e| match e {
            Effect::Damage { amount, damage_type } => Some(Damage::new(*amount, *damage_type)),
            _ => None,
        })
        .collect();
    let mut landed = ability.kind == AbilityKind::Misc; // misc abilities count every use
    if !damage.is_empty() && in_fight {
        if app.run.as_ref().is_some_and(|run| run.statuses.has(Status::Weakened)) {
            for d in &mut damage {
                d.amount = d.amount.div_ceil(2);
            }
        }
        let enemy = app.active_enemy.as_mut().expect("in a fight");
        let hits = enemy.take_hits(&damage);
        let total: u32 = hits.iter().map(|h| h.dealt).sum();
        landed |= total > 0;
        app.log.log(format!(
            "It hits the {} for {total} damage! ({}/{} hits left)",
            enemy.name(),
            enemy.current_hits,
            enemy.max_hits()
        ));
        for hit in &hits {
            if let Some(line) = affinity_message(enemy.name(), hit) {
                app.log.log(line);
            }
        }
    }

    for effect in effects.iter().filter(|e| !matches!(e, Effect::Damage { .. })) {
        apply_item_effect(app, effect);
    }
    if landed {
        count_use(app, &ability.id);
    }
    if app.active_enemy.as_ref().is_some_and(|e| e.is_dead()) {
        enemy_defeated(app);
    }
}

fn toggle_ward(app: &mut App, ability: &'static Ability, name: &str) {
    let Some(run) = app.run.as_mut() else { return };
    if run.active_ward.as_deref() == Some(ability.id.as_str()) {
        run.active_ward = None;
        app.log.log(format!("You let {name} fade."));
    } else {
        run.active_ward = Some(ability.id.clone());
        app.log.log(format!("{name} settles around you, waiting."));
    }
}

/// Take an ability's cost from the run's pools, all or nothing.
fn pay(app: &mut App, cost: &[SkillCost], name: &str) -> bool {
    let Some(run) = app.run.as_mut() else { return false };
    if let Some(short) = cost.iter().find(|c| run.pools.get(c.skill) < c.amount) {
        app.log.system(format!(
            "Not enough {:?} for {name}. (needs {}, have {})",
            short.skill,
            short.amount,
            run.pools.get(short.skill)
        ));
        return false;
    }
    for c in cost {
        run.spend(c.skill, c.amount);
    }
    true
}

/// Count a use toward the next rank, and say so when the rank becomes trainable.
fn count_use(app: &mut App, id: &str) {
    let Some(learned) = app.character.learned_mut(id) else { return };
    if learned.add_use() {
        let name = learned.display_name();
        app.log.loot(format!("{name} is ready to train to rank {}. Visit a trainer.", learned.rank + 1));
    }
}

/// The ability's log line, with "{enemy}" filled in.
fn use_text(ability: &Ability, enemy: Option<&str>) -> String {
    ability.use_text.replace("{enemy}", enemy.unwrap_or("attacker"))
}

// ---- Wards ----

/// A ward that went off against an incoming hit.
pub struct TriggeredWard {
    pub ability: &'static Ability,
    pub rank: u32,
    /// Damage it takes off the hit, before armor.
    pub reduction: u32,
}

/// Called when the player is about to take damage. If the active ward guards
/// against this type and its cost can be paid, it triggers: the cost is spent,
/// the use counted, and the reduction returned. A ward that can't be paid drops.
pub fn ward_triggers(app: &mut App, damage_type: DamageType) -> Option<TriggeredWard> {
    let run = app.run.as_mut()?;
    let id = run.active_ward.clone()?;
    let learned = app.character.learned(&id)?;
    let ability = learned.template();
    let rank = learned.rank;
    let name = learned.display_name();
    if !ability.guards_against(damage_type) {
        return None;
    }
    if ability.cost.iter().any(|c| run.pools.get(c.skill) < c.amount) {
        run.active_ward = None;
        app.log.warn(format!("{name} flickers out. You can't sustain it any longer."));
        return None;
    }
    for c in &ability.cost {
        run.spend(c.skill, c.amount);
    }

    let reduction: i32 = ability
        .effects_at(rank)
        .iter()
        .map(|e| match e {
            Effect::Defend { amount, damage_type: guarded }
                if guarded.is_none_or(|t| t == damage_type) => (*amount).max(0),
            _ => 0,
        })
        .sum();

    let target = app.active_enemy.as_ref().map(|e| e.name().to_string());
    let mut line = use_text(ability, target.as_deref());
    if reduction > 0 {
        line.push_str(&format!(" ({name} absorbs {reduction})"));
    }
    app.log.log(line);
    count_use(app, &ability.id);
    Some(TriggeredWard { ability, rank, reduction: reduction as u32 })
}

/// After the hit has landed (and the player survived): the ward's other effects.
/// Damage strikes back at the attacker, if there is one; heals and refills apply.
pub fn ward_aftermath(app: &mut App, ward: &TriggeredWard) {
    let in_fight = app.location == AppLocation::Dungeon(DungeonLocation::Monster)
        && app.active_enemy.is_some();
    for effect in ward.ability.effects_at(ward.rank) {
        match effect {
            Effect::Defend { .. } => {} // already used to reduce the hit
            Effect::Damage { .. } if !in_fight => {} // a trap has no one to strike back at
            other => apply_item_effect(app, &other), // defeats the enemy if it dies
        }
        if app.active_enemy.is_none() && in_fight {
            break; // the strike back finished it
        }
    }
}

// ---- The Ability Book ----

pub(super) fn open_ability_book(app: &mut App) {
    if app.character.abilities.is_empty() {
        app.log.system("You haven't learned any abilities yet. Disciplines are taught at a trainer.");
        return;
    }
    let title = if app.run.is_some() { "Ability Book: use" } else { "Ability Book" };
    let items = app.character.abilities.iter().map(|l| book_label(app, l)).collect();
    app.popup = Some(Popup::new(PopupKind::AbilityBook, title, items));
}

/// In a run: what using it costs and whether it's ready. In town: rank and progress.
fn book_label(app: &App, learned: &LearnedAbility) -> String {
    let ability = learned.template();
    let name = learned.display_name();
    let Some(run) = app.run.as_ref() else {
        let progress = match learned.next_rank_uses() {
            None => "max rank".to_string(),
            Some(_) if learned.ready_to_train() => "ready to train".to_string(),
            Some(needed) => format!("{}/{needed} uses", learned.uses),
        };
        return format!("{name} ({})  {progress}", kind_name(ability.kind));
    };
    let state = match ability.kind {
        AbilityKind::Defense if run.active_ward.as_deref() == Some(ability.id.as_str()) => "on".to_string(),
        AbilityKind::Defense => "off".to_string(),
        _ if app.attack_cooldown > 0 => "recovering".to_string(),
        _ => seconds(ability.cooldown_at(learned.rank).unwrap_or(0)),
    };
    format!("{name}  {} · {state}", cost_text(&ability.cost))
}

pub(super) fn book_select(app: &mut App, index: usize) {
    let Some(learned) = app.character.abilities.get(index) else { return };
    let id = learned.id.clone();
    if app.run.is_some() {
        activate(app, &id); // the book closes, back to the action
    } else {
        describe(app, &id);
        open_ability_book(app); // keep browsing
    }
}

/// Write an ability's details to the log.
fn describe(app: &mut App, id: &str) {
    let Some(learned) = app.character.learned(id) else { return };
    let ability = learned.template();
    let mut lines = vec![
        format!(
            "{} ({}, rank {} of {})",
            learned.display_name(),
            kind_name(ability.kind),
            learned.rank,
            ability.max_rank()
        ),
        ability.codex.clone(),
    ];
    let mut cost = format!("Costs {}.", cost_text(&ability.cost));
    if let Some(ticks) = ability.cooldown_at(learned.rank) {
        cost.push_str(&format!(" Recovery {}.", seconds(ticks)));
    }
    lines.push(cost);
    let effects: Vec<String> = ability.effects_at(learned.rank).iter().map(effect_text).collect();
    lines.push(format!("Effects: {}.", effects.join(", ")));
    if ability.kind == AbilityKind::Defense {
        let guards = if ability.guards.is_empty() {
            "all damage".to_string()
        } else {
            ability.guards.iter().map(|t| t.to_string()).collect::<Vec<_>>().join(", ")
        };
        lines.push(format!("Triggers against: {guards}."));
    }
    for req in &ability.requirements {
        let ok = if req.met_by(&app.character.gear) { "met" } else { "not met with your gear" };
        lines.push(format!("{} ({ok}).", req.describe()));
    }
    lines.push(match learned.next_rank_uses() {
        None => "At its highest rank.".to_string(),
        Some(_) if learned.ready_to_train() => "Ready to train at a trainer.".to_string(),
        Some(needed) => format!("Next rank: {}/{needed} uses.", learned.uses),
    });
    for line in lines {
        app.log.system(line);
    }
}

// ---- Text helpers ----

fn kind_name(kind: AbilityKind) -> &'static str {
    match kind {
        AbilityKind::Attack => "attack",
        AbilityKind::Defense => "ward",
        AbilityKind::Misc => "misc",
    }
}

fn cost_text(cost: &[SkillCost]) -> String {
    if cost.is_empty() {
        return "nothing".to_string();
    }
    cost.iter().map(|c| format!("{} {:?}", c.amount, c.skill)).collect::<Vec<_>>().join(" + ")
}

/// Ticks as seconds: 27 → "2.7s".
fn seconds(ticks: u32) -> String {
    format!("{:.1}s", ticks as f32 / 10.0)
}

fn effect_text(effect: &Effect) -> String {
    match effect {
        Effect::Damage { amount, damage_type } => format!("{amount} {damage_type} damage"),
        Effect::Heal { amount } => format!("heals {amount}"),
        Effect::Defend { amount, damage_type: Some(t) } => format!("blocks {amount} {t} damage"),
        Effect::Defend { amount, damage_type: None } => format!("blocks {amount} damage"),
        Effect::Skill { amount, skill } => format!("restores {amount} {skill:?}"),
        Effect::Capacity { slots } => format!("{slots} bag slots"),
        Effect::Cure { status: Some(s) } => format!("cures {}", s.name().to_lowercase()),
        Effect::Cure { status: None } => "cures all ailments".to_string(),
        Effect::Custom { name } => format!("special ({name})"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::combat::Enemy;
    use crate::dungeon::{Deck, DungeonRun};
    use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    fn press(app: &mut App, c: char) {
        handle_key(app, KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE));
    }

    fn last_log(app: &App) -> String {
        app.log.lines().last().map(|l| l.to_string()).unwrap_or_default()
    }

    /// A Grove Warden with all three abilities slotted, at the trainer.
    fn warden() -> App {
        let _ = crate::data::init();
        let mut app = App::new();
        for id in ["stone_throw", "mending_moss", "thorn_armor"] {
            app.character.learn(crate::data::ability(id).unwrap());
        }
        app.character.set_slot(SlotRow::Actions, 0, Some("stone_throw"));
        app.character.set_slot(SlotRow::Actions, 1, Some("mending_moss"));
        app.character.set_slot(SlotRow::Wards, 0, Some("thorn_armor"));
        app
    }

    /// Put the app in a fight with a rat that has `hits` hits.
    fn fight(app: &mut App, hits: u32) {
        let town = crate::data::town_data("greyhaven").unwrap();
        let deck = Deck::generate(town, 1, &mut rand::rng()).unwrap();
        let mut skills = app.character.total_skills();
        skills.arcana = 5;
        app.run = Some(DungeonRun::new(deck, skills));
        let mut rat = Enemy::new(crate::data::mob("dungeon_rat").unwrap());
        rat.current_hits = hits;
        app.active_enemy = Some(rat);
        app.location = AppLocation::Dungeon(DungeonLocation::Monster);
    }

    fn arcana(app: &App) -> i32 {
        app.run.as_ref().unwrap().pools.arcana
    }

    #[test]
    fn actions_from_slots() {
        let mut app = warden();
        press(&mut app, '1');
        assert!(last_log(&app).contains("only be used in the dungeon"));
        press(&mut app, '3');
        assert!(last_log(&app).contains("Slot 3 is empty"));

        fight(&mut app, 20);
        press(&mut app, '1'); // Stone Throw: 2 Earth, costs 1 Arcana, 18 ticks
        assert_eq!(app.active_enemy.as_ref().unwrap().current_hits, 18);
        assert_eq!(arcana(&app), 4);
        assert_eq!(app.attack_cooldown, 18);
        assert_eq!(app.character.learned("stone_throw").unwrap().uses, 1);

        press(&mut app, '1'); // still recovering: nothing happens
        assert_eq!(arcana(&app), 4);

        app.attack_cooldown = 0;
        app.character.current_hits = 10;
        press(&mut app, '2'); // Mending Moss heals 2, costs 1, misc counts the use
        assert_eq!(app.character.current_hits, 12);
        assert_eq!(arcana(&app), 3);
        assert_eq!(app.character.learned("mending_moss").unwrap().uses, 1);

        // Out of Arcana.
        app.run.as_mut().unwrap().pools.arcana = 0;
        app.attack_cooldown = 0;
        press(&mut app, '1');
        assert!(last_log(&app).contains("Not enough Arcana"), "{}", last_log(&app));

        // An attack ability with no enemy.
        app.active_enemy = None;
        app.location = AppLocation::Dungeon(DungeonLocation::Exploring);
        app.run.as_mut().unwrap().pools.arcana = 5;
        press(&mut app, '1');
        assert!(last_log(&app).contains("nothing to use"));

        // Killing blow ends the fight.
        fight(&mut app, 2);
        press(&mut app, '1');
        assert!(app.active_enemy.is_none());
        assert_eq!(app.location, AppLocation::Dungeon(DungeonLocation::Exploring));
    }

    #[test]
    fn wards() {
        let mut app = warden();
        app.character.current_hits = 20;
        fight(&mut app, 20);

        press(&mut app, '5');
        assert_eq!(app.run.as_ref().unwrap().active_ward.as_deref(), Some("thorn_armor"));
        assert_eq!(arcana(&app), 5); // switching on is free

        // A Physical hit: Thorn Armor absorbs 1, costs 1 Arcana, strikes back for 1 Earth.
        app.damage_player("The rat bites", Damage::new(3, DamageType::Physical));
        assert_eq!(app.character.current_hits, 18);
        assert_eq!(arcana(&app), 4);
        assert_eq!(app.active_enemy.as_ref().unwrap().current_hits, 19);
        assert_eq!(app.character.learned("thorn_armor").unwrap().uses, 1);

        // Fire isn't guarded: no trigger, no cost.
        app.damage_player("Flames", Damage::new(2, DamageType::Fire));
        assert_eq!(app.character.current_hits, 16);
        assert_eq!(arcana(&app), 4);

        // Thorns can finish the attacker; the hit still lands first.
        app.active_enemy.as_mut().unwrap().current_hits = 1;
        app.damage_player("The rat bites", Damage::new(3, DamageType::Physical));
        assert_eq!(app.character.current_hits, 14);
        assert!(app.active_enemy.is_none());

        // In a trapped room there's no one to strike back at; the reduction still works.
        app.damage_player("A dart", Damage::new(2, DamageType::Physical));
        assert_eq!(app.character.current_hits, 13);

        // Out of Arcana: the ward drops instead of triggering.
        app.run.as_mut().unwrap().pools.arcana = 0;
        app.damage_player("A dart", Damage::new(2, DamageType::Physical));
        assert_eq!(app.character.current_hits, 11);
        assert!(app.run.as_ref().unwrap().active_ward.is_none());

        // Pressing the key again switches it off.
        app.run.as_mut().unwrap().pools.arcana = 5;
        press(&mut app, '5');
        press(&mut app, '5');
        assert!(app.run.as_ref().unwrap().active_ward.is_none());
    }

    #[test]
    fn ability_book() {
        let mut app = warden();
        // Unslot Mending Moss: the book still reaches it.
        app.character.set_slot(SlotRow::Actions, 1, None);

        // In town: details go to the log and the book stays open.
        press(&mut app, 'k');
        assert_eq!(app.popup.as_ref().unwrap().kind, PopupKind::AbilityBook);
        handle_key(&mut app, KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
        handle_key(&mut app, KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        let lines: Vec<String> = app.log.lines().iter().map(|l| l.to_string()).collect();
        println!("{}", lines.join("\n"));
        assert!(lines.iter().any(|l| l.contains("Mending Moss (misc, rank 1 of 3)")));
        assert!(app.popup.is_some());
        app.popup = None;

        // In a run: selecting uses it, and the book closes.
        fight(&mut app, 20);
        app.character.current_hits = 10;
        press(&mut app, 'k');
        let labels = |app: &App| app.character.abilities.iter().map(|l| book_label(app, l)).collect::<Vec<_>>();
        println!("{:#?}", labels(&app));
        handle_key(&mut app, KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
        handle_key(&mut app, KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        assert!(app.popup.is_none());
        assert_eq!(app.character.current_hits, 12);
        println!("{:#?}", labels(&app));
    }

    #[test]
    fn ready_to_train_message() {
        let mut app = warden();
        fight(&mut app, 200);
        for _ in 0..12 {
            app.attack_cooldown = 0;
            app.run.as_mut().unwrap().pools.arcana = 5;
            press(&mut app, '1');
        }
        let learned = app.character.learned("stone_throw").unwrap();
        assert_eq!(learned.uses, 10); // stops at the threshold
        let lines: Vec<String> = app.log.lines().iter().map(|l| l.to_string()).collect();
        assert_eq!(lines.iter().filter(|l| l.contains("ready to train to rank 2")).count(), 1);
    }
}
