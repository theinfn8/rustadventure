use ratatui::style::{Color, Style};
use ratatui::text::Line;

/// Oldest messages are dropped beyond this many.
const MAX_ENTRIES: usize = 500;

/// What kind of message this is. Decides how it's drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MessageKind {
    /// Room descriptions, travel, ordinary combat lines.
    Normal,
    /// Something is about to hurt you: trap triggers, mob prep texts.
    Warning,
    /// You took damage or lost something.
    Damage,
    /// You found something.
    Loot,
    /// Game and menu feedback: bank balances, god mode.
    System,
}

impl MessageKind {
    /// How each kind is drawn. All the log's colors are decided here.
    pub fn style(self) -> Style {
        match self {
            MessageKind::Normal => Style::new(),
            MessageKind::Warning => Style::new().fg(Color::Red).bold(),
            MessageKind::Damage => Style::new().fg(Color::LightRed),
            MessageKind::Loot => Style::new().fg(Color::Yellow),
            MessageKind::System => Style::new().fg(Color::Cyan),
        }
    }
}

#[derive(Debug, Clone)]
pub struct LogEntry {
    pub kind: MessageKind,
    pub text: String,
}

/// The message log shown in the main pane.
#[derive(Debug, Clone, Default)]
pub struct MessageLog {
    entries: Vec<LogEntry>,
}

impl MessageLog {
    /// Add a message of any kind. Prefer the named helpers below.
    pub fn push(&mut self, kind: MessageKind, text: impl Into<String>) {
        self.entries.push(LogEntry { kind, text: text.into() });
        if self.entries.len() > MAX_ENTRIES {
            let extra = self.entries.len() - MAX_ENTRIES;
            self.entries.drain(..extra);
        }
    }

    /// An ordinary message.
    pub fn log(&mut self, text: impl Into<String>) {
        self.push(MessageKind::Normal, text);
    }

    /// A warning, marked with "!!" on both ends so it stands out even without color.
    pub fn warn(&mut self, text: impl Into<String>) {
        self.push(MessageKind::Warning, format!("!! {} !!", text.into()));
    }

    pub fn damage(&mut self, text: impl Into<String>) {
        self.push(MessageKind::Damage, text);
    }

    pub fn loot(&mut self, text: impl Into<String>) {
        self.push(MessageKind::Loot, text);
    }

    pub fn system(&mut self, text: impl Into<String>) {
        self.push(MessageKind::System, text);
    }

    /// The whole log as styled lines, ready for a ratatui Paragraph.
    pub fn lines(&self) -> Vec<Line<'_>> {
        self.entries
            .iter()
            .map(|entry| Line::styled(entry.text.as_str(), entry.kind.style()))
            .collect()
    }
}