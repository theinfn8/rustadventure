use std::time::{Duration, Instant};
use ratatui::crossterm::event::{self, Event};
use ratatui::widgets::{Block, Borders, Paragraph, Wrap, Scrollbar, ScrollbarOrientation, ScrollbarState};
use ratatui::{DefaultTerminal, Frame};
use ratatui::text::Line;
use ratatui::layout::{Constraint, Layout, Margin, Spacing};
use ratatui::symbols::merge::MergeStrategy;

use crate::character::Character;
use crate::dungeon_run::DungeonRun;
use crate::inventory::InventoryItem;
use crate::enemy::{Enemy, EnemyEvent};
use crate::dungeon_run::RunEnd;
use crate::menus::{end_run, handle_key, hint_text};
use crate::mob::DamageType;
use crate::popup::{Popup, Spinner};
use crate::data;
use crate::town::Town;

const HEART_RATE: Duration = Duration::from_millis(100);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppLocation {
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
    pub buffer: Vec<String>,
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
}

impl App {
    pub fn new() -> Self {
        let town = data::town(data::START_TOWN).expect("start town is checked at load");
        Self {
            running: true,
            town,
            location: AppLocation::Town(town.start_index()),
            active_enemy: None,
            buffer: Vec::new(),
            character: Character::new("Chris"),
            popup: None,
            spinner: None,
            run: None,
            attack_cooldown: 0,
            attack_cooldown_max: 0,
            pending_loot: Vec::new(),
            god_mode: false,
        }
    }

    pub fn run(&mut self, terminal: &mut DefaultTerminal) -> std::io::Result<()> {
        let mut last_heartbeat = Instant::now();
        self.buffer.push("Welcome to the adventure!".to_string());

        while self.running {
            terminal.draw(|frame| self.render(frame))?;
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
            AppLocation::Town(i) => self.town.locations.get(i).map_or("town", |spot| spot.name.as_str()),
            AppLocation::Dungeon(_) => &self.town.dungeon.name,
        }
    }

    /// Text shown when arriving at a location.
    pub fn location_description(&self, location: AppLocation) -> Option<&'static str> {
        match location {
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
            Some(EnemyEvent::Attack { text, damage, damage_type }) => {
                self.on_enemy_attack(text, damage, damage_type)
            },
            None => {}
        };
    }

    fn on_enemy_prep(&mut self, text: String) {
        self.buffer.push(text);
    }

    fn on_enemy_attack(&mut self, text: String, damage: u32, damage_type: DamageType) {
        let dealt = self.character.damage_after_defense(damage, damage_type);
        let blocked = damage - dealt;

        let detail = match (self.god_mode, blocked) {
            (true, _) => format!("{dealt} {damage_type} damage, but the gods protect you"),
            (false, 0) => format!("{dealt} {damage_type} damage"),
            (false, _) => format!("{dealt} {damage_type} damage, {blocked} blocked"),
        };
        self.buffer.push(format!("{text} ({detail})"));

        if self.god_mode {
            return;
        }
        self.character.take_damage(dealt);
        if self.character.is_dead() {
            self.buffer.push("Your strength gives out, and the world fades to black...".to_string());
            end_run(self, RunEnd::Died);
        }
    }

    pub fn render(&mut self, frame: &mut Frame) {
        // The hint bar runs along the whole bottom; everything else sits above it.
        let [main, input] = Layout::vertical([
            Constraint::Fill(1),
            Constraint::Length(3)
        ])
            .spacing(Spacing::Overlap(1))
            .areas(frame.area());
        let [description, right] = Layout::horizontal([
            Constraint::Percentage(70),
            Constraint::Fill(1), // the rest, so the right edge always meets the screen edge
        ])
            .spacing(Spacing::Overlap(1))
            .areas(main);
        let [stats, attacks, defenses, inv] = Layout::vertical([
            Constraint::Length(9), // name, level/xp, hits, 4 skills + borders
            Constraint::Length(6), // 4 slots + borders
            Constraint::Length(6),
            Constraint::Fill(1),
        ])
            .spacing(Spacing::Overlap(1))
            .areas(right);

        let content = Paragraph::new(self.buffer.join("\n"))
            .wrap(Wrap { trim: true })
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .title("")
                    .merge_borders(MergeStrategy::Exact)
            );

        // Count lines after word-wrapping at the pane's inner width (minus the
        // two side borders). line_count() includes the top/bottom borders, so
        // comparing it to the full pane height gives how far to scroll so the
        // newest text sits at the bottom.
        let inner_width = description.width.saturating_sub(2);
        let total_lines = content.line_count(inner_width);
        let max_scroll = total_lines.saturating_sub(description.height as usize);
        let content = content.scroll((u16::try_from(max_scroll).unwrap_or(u16::MAX), 0));

        let mut scrollbar_state = ScrollbarState::new(max_scroll).position(max_scroll);
        let scrollbar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
            .begin_symbol(None)
            .end_symbol(None);

        let mut hint_block = Block::default()
            .borders(Borders::ALL)
            .merge_borders(MergeStrategy::Exact);
        if self.location == AppLocation::Dungeon(DungeonLocation::Monster) {
            hint_block = hint_block.title(self.attack_readiness().right_aligned());
        }
        let hintbar = Paragraph::new(hint_text(self)).block(hint_block);

        let stats_box = self.stats_widget(stats.width.saturating_sub(2));
        let attacks_box = Self::slots_widget("(A)ttack", 1);
        let defenses_box = Self::slots_widget("(D)efense", 5);
        let inventory_box = self.inventory_widget();

        frame.render_widget(content, description);
        if max_scroll > 0 {
            frame.render_stateful_widget(scrollbar, description.inner(Margin { vertical: 1, horizontal: 0 }), &mut scrollbar_state);
        }
        frame.render_widget(hintbar, input);
        //frame.render_widget(Paragraph::new("(Q)uit"), input);
        frame.render_widget(stats_box, stats);
        frame.render_widget(attacks_box, attacks);
        frame.render_widget(defenses_box, defenses);
        frame.render_widget(inventory_box, inv);

        // Popups go last so they draw on top of everything else.
        if let Some(popup) = self.popup.as_mut() {
            popup.render(frame);
        }
        if let Some(spinner) = &self.spinner {
            spinner.render(frame);
        }

    }

    /// A bordered box with the given title, matching the rest of the UI.
    fn panel(title: &str) -> Block<'_> {
        Block::bordered().title(title).merge_borders(MergeStrategy::Exact)
    }

    /// Name, level/XP, hits and skills. `inner` is the box's width inside its borders.
    fn stats_widget(&self, inner: u16) -> Paragraph<'static> {
        let c = &self.character;
        let base = c.skills;
        let max = c.total_skills();
        // During a run, show what's left to spend; in town, everything is full.
        let current = self.run.as_ref().map_or(max, |run| run.pools);

        let half = (inner / 2) as usize;
        let skill_line = |name: &str, base: i32, current: i32, max: i32| {
            Line::from(format!("{name:<9}({base}): {current}/{max}"))
        };

        let lines = vec![
            Line::from(c.name.clone()).centered(),
            Line::from(format!("{:<half$}{}", format!("Level: {}", c.level), format!("XP: {}", c.xp))),
            Line::from(format!("Hits: {}/{}", c.current_hits, c.max_hits)),
            skill_line("Combat", base.combat, current.combat, max.combat),
            skill_line("Defense", base.defense, current.defense, max.defense),
            skill_line("Arcana", base.arcana, current.arcana, max.arcana),
            skill_line("Thievery", base.thievery, current.thievery, max.thievery),
        ];
        let title = if self.god_mode { "Stats (blessed)" } else { "Stats" };
        Paragraph::new(lines).block(Self::panel(title))
    }

    /// Four hotkey slots, numbered from `first_key`. Placeholder until abilities exist.
    fn slots_widget(title: &'static str, first_key: u32) -> Paragraph<'static> {
        let lines: Vec<Line> = (first_key..first_key + 4)
            .map(|key| Line::from(format!("{key} -")))
            .collect();
        Paragraph::new(lines).block(Self::panel(title))
    }

    /// The bag's contents. The title shows slots used out of the maximum, and gold carried.
    fn inventory_widget(&self) -> Paragraph<'static> {
        let c = &self.character;
        let mut lines: Vec<Line> = c.inventory.iter().map(|entry| Line::from(entry.label())).collect();
        if c.inventory.is_empty() {
            lines.push(Line::from("(empty)"));
        }
        let title = format!("(I)nventory {}/{} · {} gold", c.inventory.len(), c.inventory_slots(), c.gold);
        Paragraph::new(lines).block(Block::bordered().title(title).merge_borders(MergeStrategy::Exact))
    }

    /// "Attack: ready" or a filling bar while recovering, for the hint bar's border.
    fn attack_readiness(&self) -> Line<'static> {
        const WIDTH: u32 = 10;
        if self.attack_cooldown == 0 || self.attack_cooldown_max == 0 {
            return Line::from(" Attack: ready ");
        }
        let done = self.attack_cooldown_max - self.attack_cooldown;
        let filled = (done * WIDTH / self.attack_cooldown_max) as usize;
        let bar = format!("{}{}", "■".repeat(filled), "□".repeat(WIDTH as usize - filled));
        Line::from(format!(" Attack: {bar} "))
    }
}