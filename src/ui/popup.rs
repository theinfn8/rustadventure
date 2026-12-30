use ratatui::layout::Constraint;
use ratatui::style::{Style, Stylize};
use ratatui::text::Line;
use ratatui::widgets::{Block, Clear, List, ListItem, ListState, Paragraph};
use ratatui::Frame;

use crate::character::SlotRow;

/// What the popup is for. Decides what happens when the player picks an entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PopupKind {
    Inventory,
    /// The bag is full: pick something to drop for the found item, or leave it.
    SwapLoot,
    /// Bank: choose how much gold to deposit or withdraw.
    DepositGold,
    WithdrawGold,
    /// Bank: choose a bag item to store, or a stored item to take back.
    StoreItem,
    RetrieveItem,
    /// Bank: how many from the stack at this index to store or take back.
    StoreAmount(usize),
    RetrieveAmount(usize),
    /// Bank: pick gear from the bag or bank to wear.
    EquipGear,
    /// Bank: pick a worn item to take off.
    UnequipGear,
    /// Trainer: buy a discipline.
    Disciplines,
    /// Trainer: learn abilities and train ranks.
    AbilityRanks,
    /// New character: choose a starting discipline.
    StartingDiscipline,
    /// Title screen: choose a save to load.
    LoadCharacter,
    /// Title screen: choose a save to delete.
    DeleteCharacter,
    /// Are you sure? Deletes this save file number.
    ConfirmDelete(u32),
    /// Quit without saving?
    ConfirmQuit,
    /// Guild: choose where a new level's point goes.
    RaiseLevel,
    /// Every learned ability: use one (in a run) or read about it (in town).
    AbilityBook,
    /// Trainer: pick a slot in a row to fill.
    Slots(SlotRow),
    /// Trainer: pick the ability for this slot.
    FillSlot(SlotRow, usize),
}

/// A centered list the player scrolls with the arrow keys and picks from with Enter.
#[derive(Debug, Clone)]
pub struct Popup {
    pub kind: PopupKind,
    pub title: String,
    items: Vec<String>,
    state: ListState,
}

impl Popup {
    pub fn new(kind: PopupKind, title: impl Into<String>, items: Vec<String>) -> Self {
        let selected = if items.is_empty() { None } else { Some(0) };
        Self {
            kind,
            title: title.into(),
            items,
            state: ListState::default().with_selected(selected),
        }
    }

    /// Index of the highlighted entry, or None if the list is empty.
    pub fn selected(&self) -> Option<usize> {
        self.state.selected()
    }

    /// Move the highlight down, wrapping from the last entry to the first.
    pub fn next(&mut self) {
        if let Some(i) = self.state.selected() {
            self.state.select(Some((i + 1) % self.items.len()));
        }
    }

    /// Move the highlight up, wrapping from the first entry to the last.
    pub fn previous(&mut self) {
        if let Some(i) = self.state.selected() {
            let len = self.items.len();
            self.state.select(Some((i + len - 1) % len));
        }
    }

    /// Draw on top of everything else, centered on the screen.
    pub fn render(&mut self, frame: &mut Frame) {
        // Two border rows plus one row per entry (at least one, for the "empty" text).
        let height = self.items.len().max(1) as u16 + 2;
        let area = frame
            .area()
            .centered(Constraint::Percentage(50), Constraint::Length(height));

        let block = Block::bordered()
            .title(Line::from(self.title.as_str()).centered())
            .border_style(Style::new().yellow());

        frame.render_widget(Clear, area); // erase what's underneath

        if self.items.is_empty() {
            let empty = List::new([ListItem::new("(nothing here)")]).block(block);
            frame.render_widget(empty, area);
        } else {
            let list = List::new(self.items.iter().map(|s| ListItem::new(s.as_str())))
                .block(block)
                .highlight_symbol("> ")
                .highlight_style(Style::new().reversed());
            frame.render_stateful_widget(list, area, &mut self.state);
        }
    }
}

/// A centered number picker: arrow keys change the value by 1, PgUp/PgDn by 10,
/// Home/End jump to the limits, Enter confirms.
#[derive(Debug, Clone)]
pub struct Spinner {
    pub kind: PopupKind,
    pub title: String,
    min: u32,
    max: u32,
    value: u32,
    /// Shown after the number, e.g. "gold" gives "120 gold", "of 10" gives "3 of 10".
    suffix: String,
}

impl Spinner {
    /// A spinner from `min` to `max`, starting at `start` (clamped into range).
    pub fn new(
        kind: PopupKind,
        title: impl Into<String>,
        suffix: impl Into<String>,
        min: u32,
        max: u32,
        start: u32,
    ) -> Self {
        let max = max.max(min);
        Self {
            kind,
            title: title.into(),
            min,
            max,
            value: start.clamp(min, max),
            suffix: suffix.into(),
        }
    }

    pub fn value(&self) -> u32 {
        self.value
    }

    /// Change the value by `delta`, staying within min and max.
    pub fn step(&mut self, delta: i64) {
        self.value = (self.value as i64 + delta).clamp(self.min as i64, self.max as i64) as u32;
    }

    pub fn to_min(&mut self) {
        self.value = self.min;
    }

    pub fn to_max(&mut self) {
        self.value = self.max;
    }

    pub fn render(&self, frame: &mut Frame) {
        let area = frame
            .area()
            .centered(Constraint::Length(36), Constraint::Length(7));
        let block = Block::bordered()
            .title(Line::from(self.title.as_str()).centered())
            .border_style(Style::new().yellow());

        let lines = vec![
            Line::from(""),
            Line::from("▲").centered(),
            Line::from(format!("{} {}", self.value, self.suffix)).centered().bold(),
            Line::from("▼").centered(),
            Line::from(format!("{} – {}", self.min, self.max)).centered().dim(),
        ];
        frame.render_widget(Clear, area);
        frame.render_widget(Paragraph::new(lines).block(block), area);
    }
}

/// A read-only overview of everything the character is wearing, with what each piece
/// does. Drawn on top of everything else, including other popups.
pub fn render_gear_view(frame: &mut Frame, character: &crate::character::Character) {
    use crate::character::Slot;
    use crate::combat::DamageType;

    let mut lines: Vec<Line> = Slot::ALL
        .iter()
        .map(|&slot| {
            let (name, summary) = match character.gear.get(slot) {
                Some(entry) => (entry.template().name.clone(), entry.template().summary()),
                None => ("-".to_string(), String::new()),
            };
            Line::from(vec![
                format!("{:<10}", slot.name()).into(),
                format!("{name:<24}").into(),
                summary.dim(),
            ])
        })
        .collect();

    // Totals, so comparing a find against what you have is quick.
    let damage: Vec<String> = character
        .attack_damage()
        .iter()
        .map(|d| format!("{} {}", d.amount, d.damage_type))
        .collect();
    lines.push(Line::from(""));
    lines.push(Line::from(format!(
        "Attack {}  ·  Armor {} physical",
        damage.join(" + "),
        character.defense_against(DamageType::Physical)
    )));

    let height = lines.len() as u16 + 2;
    let area = frame.area().centered(Constraint::Percentage(70), Constraint::Length(height));
    let block = Block::bordered()
        .title(Line::from(" Gear ").centered())
        .title_bottom(Line::from(" Esc or V to close ").centered())
        .border_style(Style::new().yellow());
    frame.render_widget(Clear, area);
    frame.render_widget(Paragraph::new(lines).block(block), area);
}