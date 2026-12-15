use super::{column_peak, peak_label};
use crate::app::{App, AppView};
use crate::audio::stream::ChannelMode;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Style};
use ratatui::widgets::{Block, Borders};
use ratatui::Frame;

fn render_single_spectrogram(
    f: &mut Frame,
    app: &App,
    area: Rect,
    right: bool,
    title_suffix: &str,
    show_axes: bool,
) {
    let colors = app.theme().ui_colors();
    if area.width < 8 || area.height < 3 {
        return;
    }

    let (plot_rect, y_axis_w, x_axis_h) = if show_axes && area.width > 12 && area.height > 4 {
        (
            Rect {
                x: area.x + 6,
                y: area.y,
                width: area.width.saturating_sub(6),
                height: area.height.saturating_sub(1),
            },
            6,
            1,
        )
    } else {
        (area, 0, 0)
    };

    let buf = f.buffer_mut();

    // 1. Clear the Y-axis label column if present (prevents background color bleed/squares)
    if y_axis_w > 0 {
        for cy in 0..area.height {
            for cx in 0..y_axis_w {
                if let Some(cell) = buf.cell_mut((area.x + cx, area.y + cy)) {
                    cell.reset();
                }
            }
        }
    }

    // 2. Clear the X-axis label row if present
    if x_axis_h > 0 {
        let bottom_y = area.y + area.height.saturating_sub(1);
        for cx in 0..area.width {
            if let Some(cell) = buf.cell_mut((area.x + cx, bottom_y)) {
                cell.reset();
            }
        }
    }

    let rows = plot_rect.height as usize;
    let cols = plot_rect.width as usize;
    if rows > 0 {
        for cy in 0..rows {
            let top_slice =
                app.dsp
                    .spectrogram_row(cy * 2, rows * 2, app.waterfall_duration_sec, right);
            let bot_slice =
                app.dsp
                    .spectrogram_row(cy * 2 + 1, rows * 2, app.waterfall_duration_sec, right);

            for cx in 0..cols {
                let active_thresh = 0.06_f32;
                let top_val = app.dsp.spectrogram_level(column_peak(&top_slice, cx, cols));
                let bot_val = app.dsp.spectrogram_level(column_peak(&bot_slice, cx, cols));
                let top_active = top_val > active_thresh;
                let bot_active = bot_val > active_thresh;

                if let Some(cell) = buf.cell_mut((plot_rect.x + cx as u16, plot_rect.y + cy as u16))
                {
                    if app.theme().is_terminal_mono() {
                        let ch = match (top_active, bot_active) {
                            (true, true) => '█',
                            (true, false) => '▀',
                            (false, true) => '▄',
                            (false, false) => ' ',
                        };
                        cell.set_char(ch).set_fg(Color::Reset).set_bg(Color::Reset);
                    } else {
                        match (top_active, bot_active) {
                            (true, true) => {
                                let top_t = ((top_val - active_thresh) / (1.0 - active_thresh))
                                    .clamp(0.0, 1.0);
                                let bot_t = ((bot_val - active_thresh) / (1.0 - active_thresh))
                                    .clamp(0.0, 1.0);
                                let top_color = app.color_at(top_t);
                                let bot_color = app.color_at(bot_t);
                                cell.set_char('▀').set_fg(top_color).set_bg(bot_color);
                            }
                            (true, false) => {
                                let top_t = ((top_val - active_thresh) / (1.0 - active_thresh))
                                    .clamp(0.0, 1.0);
                                let top_color = app.color_at(top_t);
                                cell.set_char('▀').set_fg(top_color).set_bg(Color::Reset);
                            }
                            (false, true) => {
                                let bot_t = ((bot_val - active_thresh) / (1.0 - active_thresh))
                                    .clamp(0.0, 1.0);
                                let bot_color = app.color_at(bot_t);
                                cell.set_char('▄').set_fg(bot_color).set_bg(Color::Reset);
                            }
                            (false, false) => {
                                cell.set_char(' ').set_fg(Color::Reset).set_bg(Color::Reset);
                            }
                        }
                    }
                }
            }
        }
    }

    if app.cursor_enabled && plot_rect.width > 0 {
        let cursor_cx =
            crate::ui::cursor_column(app.cursor_pos, usize::from(plot_rect.width)) as u16;
        let abs_x = plot_rect.x + cursor_cx;
        for cy in 0..plot_rect.height {
            let abs_y = plot_rect.y + cy;
            if let Some(cell) = buf.cell_mut((abs_x, abs_y)) {
                cell.set_char('│').set_fg(colors.accent);
            }
        }
    }

    if show_axes && y_axis_w > 0 && plot_rect.height > 1 {
        let total_seconds = app.waterfall_duration_sec as f32;
        let time_labels = [
            (0.0, format!("-{:.0}s", total_seconds)),
            (0.5, format!("-{:.1}s", total_seconds * 0.5)),
            (1.0, " 0s".to_string()),
        ];

        for (rel_y, label) in time_labels {
            let ry = area.y + (rel_y * (plot_rect.height.saturating_sub(1)) as f32) as u16;
            for (ci, ch) in label.chars().enumerate() {
                let x = area.x + ci as u16;
                if x < area.x + y_axis_w as u16 {
                    if let Some(cell) = buf.cell_mut((x, ry)) {
                        cell.set_char(ch).set_fg(colors.muted).set_bg(Color::Reset);
                    }
                }
            }
        }
    }

    if show_axes && x_axis_h > 0 && plot_rect.width > 0 {
        let bottom_y = area.y + area.height.saturating_sub(1);
        let target_freqs =
            app.dsp
                .freq_scale
                .get_axis_ticks(app.dsp.min_freq, app.dsp.max_freq, plot_rect.width);

        for (freq, label) in target_freqs {
            let t = app
                .dsp
                .freq_scale
                .freq_to_t(freq, app.dsp.min_freq, app.dsp.max_freq);
            let label_len = label.len() as u16;
            let exact_x = plot_rect.x as f32 + t * (plot_rect.width.saturating_sub(1)) as f32;
            let start_x = (exact_x - (label_len as f32 / 2.0)).round() as u16;
            let clamped_x = start_x
                .max(plot_rect.x)
                .min(plot_rect.x + plot_rect.width.saturating_sub(label_len));

            for (ci, ch) in label.chars().enumerate() {
                let x = clamped_x + ci as u16;
                if x < area.x + area.width {
                    if let Some(cell) = buf.cell_mut((x, bottom_y)) {
                        cell.set_char(ch).set_fg(colors.muted).set_bg(Color::Reset);
                    }
                }
            }
        }
    }

    if !title_suffix.is_empty() {
        for (ci, ch) in title_suffix.chars().enumerate() {
            let x = plot_rect.x
                + plot_rect
                    .width
                    .saturating_sub(title_suffix.len() as u16 + 2)
                + ci as u16;
            let y = area.y;
            if let Some(cell) = buf.cell_mut((x, y)) {
                cell.set_char(ch).set_fg(colors.accent);
            }
        }
    }
}

pub fn render(f: &mut Frame, app: &App, area: Rect) {
    let colors = app.theme().ui_colors();
    let title = if app.cursor_enabled {
        format!(" Spectrogram [Cursor:{:>5.0}Hz] ", app.cursor_frequency())
    } else if app.current_view == AppView::Dashboard {
        " Spectrogram ".to_string()
    } else {
        format!(" Spectrogram [{}] ", peak_label(app.dsp.dominant_freq))
    };

    let mode = app.stream_handle.get_channel_mode();
    let block = Block::default()
        .title(title)
        .borders(Borders::ALL)
        .border_style(Style::default().fg(colors.muted));

    let inner = block.inner(area);
    f.render_widget(block, area);

    if inner.width < 8 || inner.height < 3 {
        return;
    }

    if mode == ChannelMode::StereoSplit && inner.height >= 8 {
        let split = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
            .split(inner);

        render_single_spectrogram(f, app, split[0], false, "[L]", app.show_axes);
        render_single_spectrogram(f, app, split[1], true, "[R]", app.show_axes);
    } else {
        render_single_spectrogram(
            f,
            app,
            inner,
            mode == ChannelMode::RightOnly,
            "",
            app.show_axes,
        );
    }
}

#[cfg(test)]
mod tests {
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    #[test]
    fn test_spectrogram_pixel_rendering() {
        let total_subrows = 40;
        let num_bins = 256;
        let mut raster_l: Vec<Vec<f32>> = vec![vec![0.0; num_bins]; total_subrows];

        // Simulate 50ms per subrow at 48000 Hz = 2400 samples per subrow (2.0s duration / 40 subrows)
        let samples_per_subrow = 2400;
        let mut sample_acc = 0;

        // Ingest audio in chunks of 720 samples (~15ms per UI frame at 60 FPS)
        let chunk_size = 720;
        let mut impulse_injected = false;
        let mut impulse_subrow: Option<usize> = None;

        let theme = crate::ui::theme::ColorTheme::Terminal;
        for frame in 0..60 {
            // At frame 10, inject a drum hit (impulse)
            let is_impulse = frame == 10;
            if is_impulse {
                impulse_injected = true;
            }

            sample_acc += chunk_size;
            let steps = sample_acc / samples_per_subrow;
            sample_acc %= samples_per_subrow;

            for _ in 0..steps {
                raster_l.rotate_left(1);
                let new_slice = if is_impulse {
                    vec![1.0; num_bins]
                } else {
                    vec![0.0; num_bins]
                };
                raster_l[total_subrows - 1] = new_slice;
                if let Some(pos) = impulse_subrow {
                    if pos > 0 {
                        impulse_subrow = Some(pos - 1);
                    } else {
                        impulse_subrow = None; // scrolled off top
                    }
                } else if is_impulse {
                    impulse_subrow = Some(total_subrows - 1);
                }
            }

            // Verify that if impulse is in raster, its position in raster matches impulse_subrow exactly
            let found_idx = raster_l.iter().position(|r| r[50] == 1.0);
            assert_eq!(
                found_idx, impulse_subrow,
                "Raster impulse position must strictly match tracked position!"
            );

            // Test render to Ratatui buffer:
            let rows = total_subrows / 2;
            let cols = 74;
            let backend = TestBackend::new(80, 24);
            let mut terminal = Terminal::new(backend).unwrap();

            terminal
                .draw(|f| {
                    let buf = f.buffer_mut();
                    for cy in 0..rows {
                        let top_s = &raster_l[cy * 2];
                        let bot_s = &raster_l[cy * 2 + 1];
                        for cx in 0..cols {
                            let b = (cx * num_bins) / cols;
                            let top_color = theme.map_color(top_s[b]);
                            let bot_color = theme.map_color(bot_s[b]);
                            let cell = buf.cell_mut((6 + cx as u16, cy as u16)).unwrap();
                            cell.set_char('▀').set_fg(top_color).set_bg(bot_color);
                        }
                    }
                })
                .unwrap();

            // Check the cell corresponding to the impulse
            if let Some(pos) = impulse_subrow {
                let cell_y = (pos / 2) as u16;
                let is_bot = (pos % 2) == 1;
                let buffer = terminal.backend().buffer();
                let cell = &buffer[(6 + 30, cell_y)];
                assert_eq!(cell.symbol(), "▀");
                let impulse_color = theme.map_color(1.0);
                if is_bot {
                    assert_eq!(
                        cell.bg, impulse_color,
                        "Lower half must match impulse color!"
                    );
                } else {
                    assert_eq!(
                        cell.fg, impulse_color,
                        "Upper half must match impulse color!"
                    );
                }
            }
        }
        assert!(impulse_injected);
    }
}
