pub mod braille;
pub mod theme;
pub mod views;
pub mod widgets;

use crate::app::{App, AppView};
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::{buffer::Buffer, style::Color, Frame};
use theme::UiColors;

fn frame_layout(area: Rect) -> std::rc::Rc<[Rect]> {
    Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3), // Header
            Constraint::Min(5),    // Main Content View
            Constraint::Length(1), // Footer / Keybindings
        ])
        .split(area)
}

pub fn tab_at(app: &App, area: Rect, column: u16, row: u16) -> Option<AppView> {
    widgets::header::tab_at(app, frame_layout(area)[0], column, row)
}

pub fn cursor_columns(app: &App, area: Rect) -> usize {
    let mut chart = frame_layout(area)[1];
    if app.current_view == AppView::Dashboard {
        // The spectrum and spectrogram occupy the right half of Dashboard.
        chart.width -= chart.width.div_ceil(2);
        chart.height = chart.height.div_ceil(2);
    }
    let borders = ratatui::widgets::Block::default().borders(ratatui::widgets::Borders::ALL);
    let inner = borders.inner(chart);
    let mut width = inner.width;
    if app.current_view == AppView::Isometric {
        return usize::from(width) * 3 / 4;
    }
    let plot_height = if app.stream_handle.get_channel_mode()
        == crate::audio::stream::ChannelMode::StereoSplit
        && inner.height >= 8
    {
        inner.height.div_ceil(2)
    } else {
        inner.height
    };
    if app.show_axes && width > 12 && plot_height > 4 {
        width -= 6;
    }
    usize::from(width)
}

pub fn cursor_column(position: f32, columns: usize) -> usize {
    (position * columns.saturating_sub(1) as f32).round() as usize
}

pub fn octave_cursor_column(band: usize, bands: usize, columns: usize) -> usize {
    (2 * band + 1) * columns / (2 * bands)
}

pub fn step_cursor(position: f32, columns: usize, step: isize) -> f32 {
    let last = columns.saturating_sub(1);
    let current = cursor_column(position, columns);
    let next = current.saturating_add_signed(step).min(last);
    if next == current {
        position
    } else {
        next as f32 / last as f32
    }
}

pub fn render_ui(f: &mut Frame, app: &App) {
    let size = f.area();
    let chunks = frame_layout(size);

    widgets::header::render_header(f, app, chunks[0]);

    match app.current_view {
        AppView::Dashboard => views::dashboard::render(f, app, chunks[1]),
        AppView::Oscilloscope => views::oscilloscope::render(f, app, chunks[1]),
        AppView::Spectrum => views::spectrum::render(f, app, chunks[1]),
        AppView::Octave => views::octave::render(f, app, chunks[1]),
        AppView::Waterfall => views::waterfall::render(f, app, chunks[1]),
        AppView::Isometric => views::isometric::render(f, app, chunks[1]),
        AppView::Goniometer => views::goniometer::render(f, app, chunks[1]),
    }

    widgets::footer::render_footer(f, app, chunks[2]);

    if app.show_device_modal {
        views::device_modal::render(f, app, size);
    }

    apply_palette(f.buffer_mut(), app.theme().ui_colors(), app.transparent);
}

fn apply_palette(buffer: &mut Buffer, palette: UiColors, transparent: bool) {
    for cell in &mut buffer.content {
        if !transparent && cell.bg == Color::Reset {
            cell.set_bg(palette.background);
        }
        if cell.fg == Color::Reset {
            cell.set_fg(palette.foreground);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cursor_keys_move_visible_columns_or_leave_frequency_unchanged() {
        let start = 0.502;
        assert_eq!(
            cursor_column(step_cursor(start, 40, 1), 40),
            cursor_column(start, 40) + 1
        );
        assert_eq!(step_cursor(0.99, 40, 1), 0.99);
        assert_eq!(step_cursor(start, 1, 1), start);
        assert_eq!(
            cursor_column(step_cursor(start, 40, -5), 40),
            cursor_column(start, 40) - 5
        );
    }

    #[test]
    fn forced_background_preserves_explicit_chart_colors() {
        let make_buffer = || {
            let mut buffer = Buffer::empty(Rect::new(0, 0, 2, 1));
            buffer[(1, 0)]
                .set_char('▀')
                .set_fg(Color::Yellow)
                .set_bg(Color::Red);
            buffer
        };

        let palette = theme::ColorTheme::Viridis.ui_colors();
        for transparent in [false, true] {
            let mut buffer = make_buffer();
            apply_palette(&mut buffer, palette, transparent);
            let expected = if transparent {
                Color::Reset
            } else {
                palette.background
            };
            assert_eq!(buffer[(0, 0)].bg, expected);
            assert_eq!(buffer[(0, 0)].fg, palette.foreground);
            assert_eq!(buffer[(1, 0)].bg, Color::Red);
            assert_eq!(buffer[(1, 0)].fg, Color::Yellow);
        }
    }
}
