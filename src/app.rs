use std::time::{Duration, Instant};

use ratatui::crossterm::event::{self, Event};
use ratatui::DefaultTerminal;

use crate::character::Character;
use crate::combat::{Damage, Impact};
use crate::data;
use crate::dungeon::{DungeonRun, RunEnd};
use crate::combat::{Enemy, EnemyEvent};
use crate::character::InventoryItem;
use crate::menus::{end_run, handle_key, trap_goes_off, ward_aftermath, ward_triggers};
use crate::combat::DamageType;
use crate::ui::{self, MessageLog, Popup, Spinner, TextInput};
use crate::town::Town;
use crate::dungeon::ActiveTrap;


const HEART_RATE: Duration = Duration::from_millis(100);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppLocation {
    /// The title screen: new, load or delete a character. No character is in play.
    Title,
    /// A location in the current town, by its position in town.json.
    Town(usize),
    Dungeon(DungeonLocation),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DungeonLocation {
    Entrance,
    Exploring,
    Monster,
    Trap,
    BossDoor,
    Stairs,
}


pub struct App {
    pub running: bool,
    /// The town the player is in.
    pub town: &'static Town,
    pub location: AppLocation,
    pub active_enemy: Option<Enemy>,
    /// The message log in the main pane.
    pub log: MessageLog,
    pub character: Character,
    pub popup: Option<Popup>,
    /// The number picker (e.g. for gold amounts), drawn on top like a popup.
    pub spinner: Option<Spinner>,
    /// The current trip into the dungeon, if any.
    pub run: Option<DungeonRun>,
    /// Ticks until the player can attack again (0 = ready).
    pub attack_cooldown: u32,
    /// The full length of the current cooldown, for drawing the readiness bar.
    pub attack_cooldown_max: u32,
    /// Items found with a full bag, waiting for the player to swap or leave them.
    pub pending_loot: Vec<InventoryItem>,
    /// Testing aid: when true, enemy attacks do no damage. Toggled by praying at the temple.
    pub god_mode: bool,
    /// A trap that has sprung and is counting down.
    pub active_trap: Option<ActiveTrap>,
    /// The gear overview is open (on top of any other popup).
    pub gear_view: bool,
    /// The save file this character belongs to. None on the title screen (and in tests).
    pub save_id: Option<u32>,
    /// A text box being typed in, drawn on top of everything.
    pub text_input: Option<TextInput>,
    /// The name typed for a new character, while their discipline is chosen.
    pub pending_name: Option<String>,
}

impl App {
    pub fn new() -> Self {
        let town = data::town(data::START_TOWN).expect("start town is checked at load");
        Self {
            running: true,
            town,
            location: AppLocation::Town(town.start_index()),
            active_enemy: None,
            log: MessageLog::default(),
            character: Character::new("Chris"),
            popup: None,
            spinner: None,
            run: None,
            attack_cooldown: 0,
            attack_cooldown_max: 0,
            pending_loot: Vec::new(),
            god_mode: false,
            active_trap: None,
            gear_view: false,
            save_id: None,
            text_input: None,
            pending_name: None,
        }
    }

    /// The game as it starts: on the title screen.
    pub fn at_title() -> Self {
        let mut app = Self { location: AppLocation::Title, ..Self::new() };
        // Say which mods are in play, and what they changed.
        let data = data::get();
        if !data.mods.is_empty() {
            app.log.system(format!("Mods loaded: {}.", data.mods.join(", ")));
        }
        for note in &data.load_notes {
            app.log.system(note.clone());
        }
        app
    }

    pub fn run(&mut self, terminal: &mut DefaultTerminal) -> std::io::Result<()> {
        let mut last_heartbeat = Instant::now();

        while self.running {
            terminal.draw(|frame| ui::render(self, frame))?;
            let timeout = HEART_RATE.saturating_sub(last_heartbeat.elapsed());

            if event::poll(timeout)? {
                if let Event::Key(key) = event::read()? {
                    handle_key(self, key);
                }
            }

            if last_heartbeat.elapsed() >= HEART_RATE {
                // Add heartbeat logic here
                last_heartbeat = Instant::now();
                self.on_tick();
            }
        }

        Ok(())
    }

    

    /// Name used in messages, e.g. "You enter the guild."
    pub fn location_name(&self, location: AppLocation) -> &'static str {
        match location {
            AppLocation::Title => "title screen",
            AppLocation::Town(i) => self.town.locations.get(i).map_or("town", |spot| spot.name.as_str()),
            AppLocation::Dungeon(_) => &self.town.dungeon.name,
        }
    }

    /// Text shown when arriving at a location.
    pub fn location_description(&self, location: AppLocation) -> Option<&'static str> {
        match location {
            AppLocation::Title => None,
            AppLocation::Town(i) => self.town.locations.get(i).and_then(|spot| spot.description.as_deref()),
            AppLocation::Dungeon(DungeonLocation::Entrance) => Some(&self.town.dungeon.entrance),
            AppLocation::Dungeon(_) => None,
        }
    }

    /// The town's starting location, where "back to town" leads.
    pub fn town_start(&self) -> AppLocation {
        AppLocation::Town(self.town.start_index())
    }

        fn on_tick(&mut self) {
        // Add heartbeat logic here
        self.attack_cooldown = self.attack_cooldown.saturating_sub(1);

        // A sprung trap counts down and goes off when it reaches zero.
        if let Some(active) = self.active_trap.as_mut() {
            active.ticks_left = active.ticks_left.saturating_sub(1);
            if active.ticks_left == 0 {
                trap_goes_off(self);
            }
        }

        let mut rng = rand::rng();

        let event = match self.location {
            AppLocation::Dungeon(DungeonLocation::Monster) => self
                .active_enemy
                .as_mut()
                .and_then(|enemy| enemy.tick(&mut rng)),
            _ => None,
        };
        match event {
            Some(EnemyEvent::Prep { text }) => self.on_enemy_prep(text),
            Some(EnemyEvent::Attack { text, damage, damage_type, effects }) => {
                self.on_enemy_attack(text, damage, damage_type, effects)
            },
            None => {}
        };
    }

    fn on_enemy_prep(&mut self, text: String) {
        self.log.warn(text);
    }

    fn on_enemy_attack(
        &mut self,
        text: String,
        damage: u32,
        damage_type: DamageType,
        effects: &'static [Impact],
    ) {
        if self.damage_player(&text, Damage::new(damage, damage_type)) {
            return; // died
        }
        self.apply_impacts(effects);
    }

    /// Hit the player with typed damage, reduced by armor. `source` introduces it,
    /// e.g. "Dungeon Rat attacks with Bite for 2". Returns true if the player died.
    /// An active ward that guards against the type triggers first and takes its
    /// share off the hit; whatever else it does (striking back, healing) happens
    /// after the hit lands.
    pub fn damage_player(&mut self, source: &str, damage: Damage) -> bool {
        let ward = ward_triggers(self, damage.damage_type);
        let incoming = damage.amount.saturating_sub(ward.as_ref().map_or(0, |w| w.reduction));
        let dealt = self.character.damage_after_defense(incoming, damage.damage_type);
        let blocked = incoming - dealt;
        let kind = damage.damage_type;

        let detail = match (self.god_mode, blocked) {
            (true, _) => format!("{dealt} {kind} damage, but the gods protect you"),
            (false, 0) => format!("{dealt} {kind} damage"),
            (false, _) => format!("{dealt} {kind} damage, {blocked} blocked"),
        };
        self.log.damage(format!("{source} ({detail})"));

        if !self.god_mode {
            self.character.take_damage(dealt);
            if self.check_death() {
                return true;
            }
        }
        if let Some(ward) = ward {
            ward_aftermath(self, &ward);
        }
        false
    }

    /// If the player is out of hits, end the run. Returns true if they died.
    pub fn check_death(&mut self) -> bool {
        if !self.character.is_dead() {
            return false;
        }
        self.log.damage("Your strength gives out, and the world fades to black...");
        end_run(self, RunEnd::Died);
        true
    }

    /// Apply a list of impacts from a trap or an attack. Stops early if the player dies.
    pub fn apply_impacts(&mut self, impacts: &[Impact]) {
        for impact in impacts {
            match impact {
                Impact::Damage { amount, damage_type } => {
                    if self.damage_player("You are hit", Damage::new(*amount, *damage_type)) {
                        return;
                    }
                }
                Impact::DrainSkill { skill, amount } => {
                    if let Some(run) = self.run.as_mut() {
                        let pool = run.pools.get_mut(*skill);
                        let lost = (*amount).min(*pool).max(0);
                        *pool -= lost;
                        self.log.damage(format!("You feel your {skill:?} drain away. (-{lost} {skill:?})"));
                    }
                }
                Impact::Status { status, rooms } => {
                    if let Some(run) = self.run.as_mut() {
                        run.statuses.add(*status, *rooms);
                        let lasts = match rooms {
                            0 | 1 => "until you leave this room".to_string(),
                            n => format!("{n} rooms"),
                        };
                        self.log.damage(format!("{} ({}, {lasts})", status.gained_text(), status.name()));
                    }
                }
                Impact::StealGold { percent } => {
                    let lost = self.character.gold * percent.min(&100) / 100;
                    self.character.gold -= lost;
                    if lost > 0 {
                        self.log.damage(format!("Your coin purse feels lighter. ({lost} gold lost)"));
                    }
                }
            }
        }
    }
}