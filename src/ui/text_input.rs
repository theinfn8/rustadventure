//! A one-line text box, drawn on top like a popup. Used for naming a character.

use ratatui::layout::{Constraint, Flex, Layout, Rect};
use ratatui::style::Stylize;
use ratatui::text::Line;
use ratatui::widgets::{Block, Clear, Paragraph};
use ratatui::Frame;

/// What the typed text is for, so Enter knows what to do with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextPurpose {
    CharacterName,
}

#[derive(Debug, Clone)]
pub struct TextInput {
    pub purpose: TextPurpose,
    pub title: String,
    pub value: String,
    pub max_len: usize,
}

impl TextInput {
    pub fn new(purpose: TextPurpose, title: impl Into<String>, max_len: usize) -> Self {
        Self { purpose, title: title.into(), value: String::new(), max_len }
    }

    /// Add a typed character, up to the length limit. Control characters are ignored.
    pub fn push(&mut self, c: char) {
        if !c.is_control() && self.value.chars().count() < self.max_len {
            self.value.push(c);
        }
    }

    pub fn backspace(&mut self) {
        self.value.pop();
    }

    /// The text with spaces trimmed from both ends.
    pub fn trimmed(&self) -> &str {
        self.value.trim()
    }

    pub fn render(&self, frame: &mut Frame) {
        let width = (self.max_len as u16 + 6).max(self.title.chars().count() as u16 + 4);
        let [row] = Layout::vertical([Constraint::Length(3)]).flex(Flex::Center).areas(frame.area());
        let [area] = Layout::horizontal([Constraint::Length(width)]).flex(Flex::Center).areas(row);
        let area = Rect { width: area.width.min(frame.area().width), ..area };
        let text = Line::from(vec![self.value.clone().into(), "█".slow_blink()]);
        frame.render_widget(Clear, area);
        frame.render_widget(Paragraph::new(text).block(Block::bordered().title(self.title.as_str())), area);
    }
}
