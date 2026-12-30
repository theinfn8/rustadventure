//! Drawing the screen. Everything here only reads the game state (apart from the
//! list popups, whose scroll position ratatui updates while drawing them).

mod log;
mod popup;
mod text_input;

pub use log::MessageLog;
pub use popup::{Popup, PopupKind, Spinner};
pub use text_input::{TextInput, TextPurpose};

use popup::render_gear_view;
use ratatui::layout::{Constraint, Layout, Margin, Spacing};
use ratatui::style::{Color, Style, Stylize};
use ratatui::symbols::merge::MergeStrategy;
use ratatui::text::Line;
use ratatui::widgets::{Block, Borders, Paragraph, Scrollbar, ScrollbarOrientation, ScrollbarState, Wrap};
use ratatui::Frame;

use crate::app::{App, AppLocation, DungeonLocation};
use crate::character::{SlotRow, SLOT_COUNT};
use crate::menus::hint_text;

/// The ward that's switched on, for the hint bar's border: " Ward: Ember Ward ".
fn ward_summary(app: &App) -> Option<Line<'static>> {
    let id = app.run.as_ref()?.active_ward.as_deref()?;
    let learned = app.character.learned(id)?;
    Some(Line::from(format!(" Ward: {} ", learned.display_name())).green())
}

/// The active statuses, for the hint bar's border, e.g. " Poisoned (3) · Confused (1) ".
fn status_summary(app: &App) -> Option<Line<'static>> {
    let statuses = &app.run.as_ref()?.statuses;
    if statuses.is_empty() {
        return None;
    }
    let parts: Vec<String> =
        statuses.iter().map(|a| format!("{} ({})", a.status.name(), a.rooms_left)).collect();
    Some(Line::styled(format!(" {} ", parts.join(" · ")), Style::new().fg(Color::LightRed)))
}

pub fn render(app: &mut App, frame: &mut Frame) {
    if app.location == AppLocation::Title {
        render_title(app, frame);
        return;
    }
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

    let content = Paragraph::new(app.log.lines())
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
    if app.location == AppLocation::Dungeon(DungeonLocation::Monster) {
        hint_block = hint_block.title(attack_readiness(app).left_aligned());
    }
    if let Some(countdown) = trap_countdown(app) {
        hint_block = hint_block.title(countdown.right_aligned());
    }
    if let Some(ward) = ward_summary(app) {
        hint_block = hint_block.title(ward.left_aligned());
    }
    if let Some(statuses) = status_summary(app) {
        hint_block = hint_block.title(statuses.left_aligned());
    }
    let hintbar = Paragraph::new(hint_text(app)).block(hint_block);

    let stats_box = stats_widget(app, stats.width.saturating_sub(2));
    let attacks_box = slots_widget(app, SlotRow::Actions);
    let defenses_box = slots_widget(app, SlotRow::Wards);
    let inventory_box = inventory_widget(app);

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
    if let Some(popup) = app.popup.as_mut() {
        popup.render(frame);
    }
    if let Some(spinner) = &app.spinner {
        spinner.render(frame);
    }
    if app.gear_view {
        render_gear_view(frame, &app.character);
    }
    if let Some(input) = &app.text_input {
        input.render(frame);
    }
}

/// The title screen: the intro text above the message log, no character panels.
fn render_title(app: &mut App, frame: &mut Frame) {
    let [main, input] = Layout::vertical([Constraint::Fill(1), Constraint::Length(3)])
        .spacing(Spacing::Overlap(1))
        .areas(frame.area());
    let intro = Paragraph::new(crate::menus::title_lines()).wrap(Wrap { trim: true });
    let intro_height = intro.line_count(main.width.saturating_sub(4)) as u16 + 1;
    let [top, bottom] = Layout::vertical([Constraint::Length(intro_height + 2), Constraint::Fill(1)])
        .spacing(Spacing::Overlap(1))
        .areas(main);
    frame.render_widget(intro.block(Block::bordered().merge_borders(MergeStrategy::Exact).padding(ratatui::widgets::Padding::horizontal(1))), top);
    let log = Paragraph::new(app.log.lines())
        .wrap(Wrap { trim: true })
        .block(Block::bordered().merge_borders(MergeStrategy::Exact));
    frame.render_widget(log, bottom);
    let hints = Paragraph::new(hint_text(app))
        .block(Block::bordered().merge_borders(MergeStrategy::Exact));
    frame.render_widget(hints, input);

    if let Some(popup) = app.popup.as_mut() {
        popup.render(frame);
    }
    if let Some(input) = &app.text_input {
        input.render(frame);
    }
}

/// A bordered box with the given title, matching the rest of the UI.
fn panel(title: &str) -> Block<'_> {
    Block::bordered().title(title).merge_borders(MergeStrategy::Exact)
}

/// Name, level/XP, hits and skills. `inner` is the box's width inside its borders.
fn stats_widget(app: &App, inner: u16) -> Paragraph<'static> {
    let c = &app.character;
    let base = c.skills;
    let max = c.total_skills();
    // During a run, show what's left to spend; in town, everything is full.
    let current = app.run.as_ref().map_or(max, |run| run.pools);

    let half = (inner / 2) as usize;
    let skill_line = |name: &str, base: i32, current: i32, max: i32| {
        Line::from(format!("{name:<9}({base}): {current}/{max}"))
    };

    let lines = vec![
        Line::from(c.name.clone()).centered(),
        Line::from(format!("{:<half$}{}", format!("Level: {}", c.level), xp_text(app))),
        Line::from(format!("Hits: {}/{}", c.current_hits, c.max_hits)),
        skill_line("Combat", base.combat, current.combat, max.combat),
        skill_line("Defense", base.defense, current.defense, max.defense),
        skill_line("Arcana", base.arcana, current.arcana, max.arcana),
        skill_line("Thievery", base.thievery, current.thievery, max.thievery),
    ];
    let title = if app.god_mode { "Stats (+) · (V)iew gear" } else { "Stats · (V)iew gear" };
    Paragraph::new(lines).block(panel(title))
}

/// "XP: 40/100", with this run's unbanked XP added during a run: "XP: 40/100 +25".
/// A ↑ marks a level ready to raise at the Guild.
fn xp_text(app: &App) -> String {
    let c = &app.character;
    let run_xp = app.run.as_ref().map_or(0, |run| run.xp);
    let mut text = format!("XP: {}/{}", c.xp, c.xp_needed());
    if run_xp > 0 {
        text.push_str(&format!(" +{run_xp}"));
    }
    if c.xp + run_xp >= c.xp_needed() {
        text.push('↑');
    }
    text
}

/// One row of ability slots: "1 Fire Bolt II", or "1 -" when empty.
/// The ward that's switched on is marked and highlighted.
fn slots_widget(app: &App, row: SlotRow) -> Paragraph<'static> {
    let active_ward = app.run.as_ref().and_then(|run| run.active_ward.as_deref());
    let lines: Vec<Line> = (0..SLOT_COUNT)
        .map(|i| {
            let key = row.first_key() + i;
            match app.character.slotted(row, i) {
                Some(learned) if active_ward == Some(learned.id.as_str()) => {
                    Line::from(format!("{key} {} ◆", learned.display_name())).green().bold()
                }
                Some(learned) => Line::from(format!("{key} {}", learned.display_name())),
                None => Line::from(format!("{key} -")).dim(),
            }
        })
        .collect();
    let title = match row {
        SlotRow::Actions => "Actions · Ability Boo(k)",
        SlotRow::Wards => "Wards",
    };
    Paragraph::new(lines).block(panel(title))
}

/// The bag's contents. The title shows slots used out of the maximum, and gold carried.
fn inventory_widget(app: &App) -> Paragraph<'static> {
    let c = &app.character;
    let mut lines: Vec<Line> = c.inventory.iter().map(|entry| Line::from(entry.label())).collect();
    if c.inventory.is_empty() {
        lines.push(Line::from("(empty)"));
    }
    let title = format!("(I)nventory {}/{} · {} gold", c.inventory.len(), c.inventory_slots(), c.gold);
    Paragraph::new(lines).block(Block::bordered().title(title).merge_borders(MergeStrategy::Exact))
}

/// The sprung trap's countdown for the hint bar's border: a draining bar and seconds left.
fn trap_countdown(app: &App) -> Option<Line<'static>> {
    const WIDTH: u32 = 10;
    let active = app.active_trap?;
    let left = (active.ticks_left * WIDTH).div_ceil(active.trap.rate.max(1)) as usize;
    let bar = format!("{}{}", "■".repeat(left), "□".repeat(WIDTH as usize - left));
    let seconds = active.ticks_left as f32 / 10.0;
    Some(Line::styled(
        format!(" Trap: {bar} {seconds:.1}s "),
        Style::new().fg(Color::Red),
    ))
}

/// "Attack: ready" or a filling bar while recovering, for the hint bar's border.
fn attack_readiness(app: &App) -> Line<'static> {
    const WIDTH: u32 = 10;
    if app.attack_cooldown == 0 || app.attack_cooldown_max == 0 {
        return Line::from(" Attack: ready ");
    }
    let done = app.attack_cooldown_max - app.attack_cooldown;
    let filled = (done * WIDTH / app.attack_cooldown_max) as usize;
    let bar = format!("{}{}", "■".repeat(filled), "□".repeat(WIDTH as usize - filled));
    Line::from(format!(" Attack: {bar} "))
}



