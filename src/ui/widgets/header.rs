use crate::app::{App, AppView};
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph, Tabs};
use ratatui::Frame;

const TABS: [(AppView, &str); 7] = [
    (AppView::Dashboard, "[1] Dash"),
    (AppView::Oscilloscope, "[2] Scope"),
    (AppView::Spectrum, "[3] Spectrum"),
    (AppView::Octave, "[4] Octave"),
    (AppView::Waterfall, "[5] Spectrogram"),
    (AppView::Isometric, "[6] Waterfall"),
    (AppView::Goniometer, "[7] Goniometer"),
];

struct HeaderLayout {
    tabs: Rect,
    device: Rect,
    start_idx: usize,
    end_idx: usize,
    selected_tab: usize,
    dev_name: String,
    pair_tag: String,
}

fn header_layout(app: &App, area: Rect) -> HeaderLayout {
    // Prepare device & channel pair info first to size the right box dynamically.
    let name = &app.stream_handle.device_name;
    let dev_name = if name.chars().count() > 10 {
        format!("{}...", name.chars().take(8).collect::<String>())
    } else if name.is_empty() {
        "Default".to_string()
    } else {
        name.clone()
    };
    let pair_idx = app.stream_handle.get_selected_pair();
    let mode = app.channel_mode_label(app.current_view);
    let pair_tag = format!(
        "P{}: {}-{} ({})",
        pair_idx + 1,
        pair_idx * 2 + 1,
        pair_idx * 2 + 2,
        mode
    );
    let info_text_len = Line::raw(dev_name.as_str()).width() + 3 + pair_tag.len();
    let dev_box_w = (info_text_len as u16 + 2).min(area.width.saturating_sub(25));

    let chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Min(20),           // Tabs take all remaining space
            Constraint::Length(dev_box_w), // Device info box is tightly sized
        ])
        .split(area);

    let selected_tab = TABS
        .iter()
        .position(|(view, _)| *view == app.current_view)
        .expect("every view has a tab");

    // Calculate tab scrolling ensuring selected_tab is 100% fully visible without truncation
    let avail_w = chunks[0].width.saturating_sub(2) as usize;
    let tab_w = |i: usize| TABS[i].1.len() + 1; // +1 for 1-char divider '│'

    // Step 1: Start with selected_tab guaranteed in full
    let mut start_idx = selected_tab;
    let mut end_idx = selected_tab;
    let mut used_w = TABS[selected_tab].1.len();

    // Step 2: Expand backwards to fit earlier tabs
    for i in (0..selected_tab).rev() {
        let w = tab_w(i);
        if used_w + w <= avail_w {
            used_w += w;
            start_idx = i;
        } else {
            break;
        }
    }

    // Step 3: Expand forwards to fit subsequent tabs
    for i in (selected_tab + 1)..TABS.len() {
        let w = tab_w(i);
        if used_w + w <= avail_w {
            used_w += w;
            end_idx = i;
        } else {
            break;
        }
    }

    HeaderLayout {
        tabs: chunks[0],
        device: chunks[1],
        start_idx,
        end_idx,
        selected_tab,
        dev_name,
        pair_tag,
    }
}

pub fn tab_at(app: &App, area: Rect, column: u16, row: u16) -> Option<AppView> {
    let layout = header_layout(app, area);
    let tabs = Block::default().borders(Borders::ALL).inner(layout.tabs);
    if row != tabs.y || tabs.height == 0 || column < tabs.x || column >= tabs.right() {
        return None;
    }

    let mut x = tabs.x;
    for &(view, title) in &TABS[layout.start_idx..=layout.end_idx] {
        let end = x.saturating_add(title.len() as u16);
        if column >= x && column < end {
            return Some(view);
        }
        x = end.saturating_add(1);
    }
    None
}

pub fn render_header(f: &mut Frame, app: &App, area: Rect) {
    let colors = app.theme().ui_colors();
    let bar_bg = Color::Reset;
    let border_color = colors.muted;
    let HeaderLayout {
        tabs,
        device,
        start_idx,
        end_idx,
        selected_tab,
        dev_name,
        pair_tag,
    } = header_layout(app, area);

    let has_hidden_before = start_idx > 0;
    let has_hidden_after = end_idx < TABS.len() - 1;

    let tabs_title = match (has_hidden_before, has_hidden_after) {
        (true, true) => " ◀ Views [1-7/Tab] ▶ ",
        (true, false) => " ◀ Views [1-7/Tab] ",
        (false, true) => " Views [1-7/Tab] ▶ ",
        (false, false) => " Views [1-7/Tab] ",
    };

    let visible_titles: Vec<Span> = (start_idx..=end_idx)
        .map(|i| Span::raw(TABS[i].1))
        .collect();

    let visible_selected = selected_tab - start_idx;

    let widget = Tabs::new(visible_titles)
        .padding("", "")
        .divider(Span::styled(
            "│",
            Style::default().fg(border_color).bg(bar_bg),
        ))
        .block(
            Block::default()
                .title(tabs_title)
                .borders(Borders::ALL)
                .border_style(Style::default().fg(border_color).bg(bar_bg))
                .style(Style::default().bg(bar_bg)),
        )
        .select(visible_selected)
        .style(Style::default().fg(Color::Reset).bg(bar_bg))
        .highlight_style(colors.selected);
    f.render_widget(widget, tabs);

    // 3. Audio Device & Channel status
    let metrics_text = vec![Line::from(vec![
        Span::styled(
            dev_name,
            Style::default()
                .fg(colors.secondary)
                .bg(bar_bg)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(" │ ", Style::default().fg(border_color).bg(bar_bg)),
        Span::styled(
            pair_tag,
            Style::default()
                .fg(colors.accent)
                .bg(bar_bg)
                .add_modifier(Modifier::BOLD),
        ),
    ])];
    let metrics_block = Paragraph::new(metrics_text)
        .style(Style::default().bg(bar_bg))
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(border_color).bg(bar_bg))
                .style(Style::default().bg(bar_bg)),
        );
    f.render_widget(metrics_block, device);
}
