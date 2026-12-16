use crate::app::App;
use crate::audio::stream::ChannelMode;
use crate::ui::theme::ColorTheme;
use ratatui::layout::{Alignment, Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::{Block, Borders, Clear, List, ListItem, Paragraph};
use ratatui::Frame;

fn modal_layout(area: Rect, external_themes: bool) -> (Rect, std::rc::Rc<[Rect]>) {
    let compact = area.height < 30;
    let popup_layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage(4),
            Constraint::Percentage(92),
            Constraint::Percentage(4),
        ])
        .split(area);

    let modal_area = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage(8),
            Constraint::Percentage(84),
            Constraint::Percentage(8),
        ])
        .split(if compact { area } else { popup_layout[1] })[1];

    let inner_area = Block::default().borders(Borders::ALL).inner(modal_area);
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Min(3),                              // Device List
            Constraint::Length(if compact { 3 } else { 4 }), // Channel Pair Selector
            Constraint::Length(if compact { 3 } else { 4 }), // Channel Mode Selector
            Constraint::Length(4 + u16::from(external_themes) + u16::from(inner_area.width < 90)), // Theme Selector
            Constraint::Length(3), // Background Selector
            Constraint::Length(if compact { 3 } else { 4 }), // Interpolation Switch
            Constraint::Length(if compact { 2 } else { 3 }), // Instructions
        ])
        .split(inner_area);

    (modal_area, chunks)
}

#[derive(Clone, Copy)]
enum Action {
    Device(usize),
    Pair(usize),
    Mode(ChannelMode),
    Theme(usize),
    Transparency(bool),
    Interpolation(bool),
    Apply,
    Cancel,
}

type Pill = (String, bool, Action);
type Group = (&'static str, Vec<Vec<Pill>>);

fn groups(app: &App) -> Vec<Group> {
    let pair = (0..app.modal_pair_count())
        .map(|p| {
            (
                format!(" [{}] In {}-{} ", p + 1, p * 2 + 1, p * 2 + 2),
                p == app.pair_modal_selected,
                Action::Pair(p),
            )
        })
        .collect();
    let modes = [
        ChannelMode::StereoSplit,
        ChannelMode::LeftOnly,
        ChannelMode::RightOnly,
        ChannelMode::MonoMix,
    ]
    .into_iter()
    .map(|mode| {
        (
            format!(" {} ", mode.name()),
            mode == app.mode_modal_selected,
            Action::Mode(mode),
        )
    })
    .collect();

    let builtin = ColorTheme::ALL.len();
    let mut themes = Vec::new();
    if app.themes.len() > builtin {
        let index = app.theme_index.max(builtin);
        let last = app.themes.len() - 1;
        themes.push(vec![
            (
                " ‹ ".to_string(),
                false,
                Action::Theme(if index == builtin { last } else { index - 1 }),
            ),
            (
                format!(" {} ", app.themes[index].name()),
                app.theme_index == index,
                Action::Theme(index),
            ),
            (
                " › ".to_string(),
                false,
                Action::Theme(if index == last { builtin } else { index + 1 }),
            ),
        ]);
    }
    for indices in [builtin - 2..builtin, 0..builtin - 2] {
        themes.push(
            indices
                .map(|i| {
                    (
                        format!(" {} ", app.themes[i].name()),
                        i == app.theme_index,
                        Action::Theme(i),
                    )
                })
                .collect(),
        );
    }

    let transparency = [
        (" [ON] Transparent ", true),
        (" [OFF] Theme background ", false),
    ]
    .into_iter()
    .map(|(label, value)| {
        (
            label.to_string(),
            value == app.transparent,
            Action::Transparency(value),
        )
    })
    .collect();
    vec![
        (" 2. Stereo Channel Pair [←/→/1-9] ", vec![pair]),
        (" 3. Channel Mode [m] ", vec![modes]),
        (" 4. Color Theme [c/C] ", themes),
        (" 5. Transparency [b/B] ", vec![transparency]),
        (
            " 6. Interpolation [i] ",
            vec![vec![
                (
                    " [ON] Smooth ".to_string(),
                    app.modal_interpolate,
                    Action::Interpolation(true),
                ),
                (
                    " [OFF] Discrete ".to_string(),
                    !app.modal_interpolate,
                    Action::Interpolation(false),
                ),
            ]],
        ),
        (
            "",
            vec![vec![
                (" [Enter] Apply & Close ".to_string(), false, Action::Apply),
                (" [Esc] Cancel ".to_string(), false, Action::Cancel),
            ]],
        ),
    ]
}

fn pill_positions(area: Rect, rows: &[Vec<Pill>]) -> Vec<(Rect, &Pill)> {
    let mut positions = Vec::new();
    let mut y = area.y;
    for row in rows {
        let mut start = 0;
        while start < row.len() && y < area.bottom() && area.width > 0 {
            let mut end = start;
            let mut width = 0;
            while end < row.len() {
                let item_width = Line::raw(row[end].0.as_str())
                    .width()
                    .min(usize::from(area.width));
                if width + item_width > usize::from(area.width) {
                    break;
                }
                width += item_width;
                end += 1;
            }
            let mut x = area.x + (area.width - width as u16) / 2;
            for pill in &row[start..end] {
                let width = Line::raw(pill.0.as_str())
                    .width()
                    .min(usize::from(area.width)) as u16;
                positions.push((Rect::new(x, y, width, 1), pill));
                x += width;
            }
            start = end;
            y += 1;
        }
    }
    positions
}

fn contains(area: Rect, column: u16, row: u16) -> bool {
    (area.x..area.right()).contains(&column) && (area.y..area.bottom()).contains(&row)
}

fn panel(area: Rect, title: &str, error: bool) -> Rect {
    if title.is_empty() {
        let skip = u16::from(error && area.height > 0);
        Rect::new(area.x, area.y + skip, area.width, area.height - skip)
    } else {
        Block::default().borders(Borders::ALL).inner(area)
    }
}

fn device_offset(app: &App, list: Rect) -> usize {
    app.device_modal_selected
        .map_or(0, |row| row + 1)
        .saturating_sub(usize::from(list.height))
}

pub fn scroll_devices(app: &mut App, area: Rect, column: u16, row: u16, up: bool) {
    let (_, chunks) = modal_layout(area, app.themes.len() > ColorTheme::ALL.len());
    if contains(chunks[0], column, row) {
        let current = app.device_modal_selected;
        app.select_modal_device(if up {
            current.unwrap_or(0).saturating_sub(1)
        } else {
            current.map_or(0, |row| row + 1)
        });
    }
}

pub fn click(app: &mut App, area: Rect, column: u16, row: u16) {
    let (_, chunks) = modal_layout(area, app.themes.len() > ColorTheme::ALL.len());
    let list = panel(chunks[0], "devices", false);
    let groups = groups(app);
    let action = if contains(list, column, row) {
        Some(Action::Device(
            device_offset(app, list) + usize::from(row - list.y),
        ))
    } else {
        groups
            .iter()
            .zip(&chunks[1..])
            .find_map(|((title, rows), &chunk)| {
                pill_positions(panel(chunk, title, app.device_modal_error.is_some()), rows)
                    .into_iter()
                    .find(|(rect, _)| contains(*rect, column, row))
                    .map(|(_, pill)| pill.2)
            })
    };
    match action {
        Some(Action::Device(index)) => app.select_modal_device(index),
        Some(Action::Pair(pair)) => app.pair_modal_selected = pair,
        Some(Action::Mode(mode)) => app.mode_modal_selected = mode,
        Some(Action::Theme(theme)) => app.set_theme(theme),
        Some(Action::Transparency(value)) => app.transparent = value,
        Some(Action::Interpolation(value)) => app.modal_interpolate = value,
        Some(Action::Apply) => app.apply_device_modal(),
        Some(Action::Cancel) => app.cancel_device_modal(),
        None => {}
    }
}

pub fn render(f: &mut Frame, app: &App, area: Rect) {
    let colors = app.theme().ui_colors();
    let (modal_area, chunks) = modal_layout(area, app.themes.len() > ColorTheme::ALL.len());
    // Clear underlying cells so underlying charts don't bleed through
    f.render_widget(Clear, modal_area);

    let modal_block = Block::default()
        .title(" Audio Settings & Configuration [S] ")
        .title_alignment(Alignment::Center)
        .borders(Borders::ALL)
        .border_style(
            Style::default()
                .fg(colors.accent)
                .add_modifier(Modifier::BOLD),
        );

    f.render_widget(modal_block, modal_area);

    // 1. Device List
    let items: Vec<ListItem> = app
        .available_devices
        .iter()
        .enumerate()
        .skip(device_offset(app, panel(chunks[0], "devices", false)))
        .map(|(i, dev)| {
            let is_selected = Some(i) == app.device_modal_selected;
            let is_current = Some(i) == app.active_device_row;

            let prefix = if is_selected { " ▶ " } else { "   " };
            let mark = if is_current {
                " [ACTIVE]"
            } else if dev.is_default {
                " [DEFAULT]"
            } else {
                ""
            };
            let ch_info = format!(" ({} ch)", dev.channels);

            let style = if is_selected {
                colors.selected
            } else if is_current {
                Style::default()
                    .fg(colors.secondary)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default()
            };

            ListItem::new(format!("{}{}{}{}", prefix, dev.name, ch_info, mark)).style(style)
        })
        .collect();

    let list = List::new(items).block(
        Block::default()
            .title(" 1. Select Audio Input Device [↑/↓] ")
            .title_alignment(Alignment::Center)
            .borders(Borders::ALL)
            .border_style(Style::default().fg(colors.secondary)),
    );
    f.render_widget(list, chunks[0]);

    for ((title, rows), &chunk) in groups(app).iter().zip(&chunks[1..]) {
        if title.is_empty() {
            if let Some(error) = &app.device_modal_error {
                f.render_widget(
                    Paragraph::new(Line::styled(
                        error.as_str(),
                        Style::default().fg(colors.warning),
                    ))
                    .alignment(Alignment::Center),
                    Rect::new(chunk.x, chunk.y, chunk.width, chunk.height.min(1)),
                );
            }
        } else {
            f.render_widget(
                Block::default()
                    .title(*title)
                    .title_alignment(Alignment::Center)
                    .borders(Borders::ALL)
                    .border_style(Style::default().fg(colors.secondary)),
                chunk,
            );
        }
        let inner = panel(chunk, title, app.device_modal_error.is_some());
        for (rect, (label, selected, _)) in pill_positions(inner, rows) {
            let style = if *selected {
                colors.selected
            } else {
                Style::default()
            };
            f.render_widget(Paragraph::new(Line::styled(label.as_str(), style)), rect);
        }
    }
}
