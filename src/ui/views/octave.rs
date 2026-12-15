use super::column_peak;
use crate::app::App;
use crate::audio::stream::ChannelMode;
use crate::ui::braille::BrailleCanvas;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::Style;
use ratatui::widgets::{Block, Borders};
use ratatui::Frame;

fn render_single_octave(
    f: &mut Frame,
    app: &App,
    area: Rect,
    values: &[f32],
    peaks: &[f32],
    title_suffix: &str,
    show_axes: bool,
) {
    let colors = app.theme().ui_colors();
    if area.width < 4 || area.height < 3 {
        return;
    }

    let (plot_rect, y_axis_w, x_axis_h) = if show_axes && area.width > 12 && area.height > 4 {
        (
            Rect {
                x: area.x + 6,
                y: area.y,
                width: area.width - 6,
                height: area.height - 1,
            },
            6,
            1,
        )
    } else {
        (area, 0, 0)
    };

    let mut canvas = BrailleCanvas::new(plot_rect.width as usize, plot_rect.height as usize);
    let pw = canvas.pixel_width;
    let ph = canvas.pixel_height;

    // Draw horizontal dB grid lines
    if show_axes {
        for db_level in [0.25, 0.5, 0.75] {
            let py = (ph as f32 * (1.0 - db_level)) as usize;
            for px in (0..pw).step_by(6) {
                canvas.set_pixel(px, py, colors.grid);
            }
        }
    }

    let num_bands = values.len();
    if num_bands > 0 && pw > 0 {
        for px in 0..pw {
            // Gap between columns if wide enough.
            if pw / num_bands >= 3 && px * num_bands / pw != (px + 1) * num_bands / pw {
                continue;
            }

            let val = column_peak(values, px, pw).clamp(0.0, 1.0);
            let peak_val = column_peak(peaks, px, pw).clamp(val, 1.0);
            let top_py = ((1.0 - val) * (ph - 1) as f32).round() as usize;
            let peak_py = ((1.0 - peak_val) * (ph - 1) as f32).round() as usize;

            // Draw bar column
            for py in top_py..ph {
                let col_intensity = 1.0 - (py as f32 / ph as f32);
                canvas.set_pixel(px, py, app.color_at(col_intensity));
            }

            // Peak hold marker (cap) on top
            canvas.set_pixel(px, peak_py, colors.warning);
        }
    }

    // Render Braille canvas to ratatui buffer
    let buf = f.buffer_mut();
    for cy in 0..plot_rect.height as usize {
        for cx in 0..plot_rect.width as usize {
            let (ch, color) = canvas.get_char(cx, cy);
            let cell = buf.cell_mut((plot_rect.x + cx as u16, plot_rect.y + cy as u16));
            if let Some(cell) = cell {
                cell.set_char(ch).set_fg(color);
            }
        }
    }

    if app.cursor_enabled && plot_rect.width > 0 {
        let frequency = app.cursor_frequency();
        let bands = &app.dsp.octave_analyzer.bands;
        if let Some(band) = bands
            .iter()
            .position(|&(_, low, high)| (low..=high).contains(&frequency))
        {
            let x = plot_rect.x
                + crate::ui::octave_cursor_column(band, bands.len(), usize::from(plot_rect.width))
                    as u16;
            for y in plot_rect.y..plot_rect.bottom() {
                if let Some(cell) = buf.cell_mut((x, y)) {
                    cell.set_char('│').set_fg(colors.accent);
                }
            }
        }
    }

    // Y-Axis dB Labels
    if show_axes && y_axis_w > 0 {
        let db_labels = [
            (plot_rect.y, format!("{:>3.0}dB", app.dsp.max_db)),
            (
                plot_rect.y + plot_rect.height / 4,
                format!(
                    "{:>3.0}dB",
                    app.dsp.max_db - (app.dsp.max_db - app.dsp.min_db) * 0.25
                ),
            ),
            (
                plot_rect.y + plot_rect.height / 2,
                format!(
                    "{:>3.0}dB",
                    app.dsp.max_db - (app.dsp.max_db - app.dsp.min_db) * 0.5
                ),
            ),
            (
                plot_rect.y + (plot_rect.height * 3) / 4,
                format!(
                    "{:>3.0}dB",
                    app.dsp.max_db - (app.dsp.max_db - app.dsp.min_db) * 0.75
                ),
            ),
            (
                plot_rect.y + plot_rect.height.saturating_sub(1),
                format!("{:>3.0}dB", app.dsp.min_db),
            ),
        ];

        for (ry, label) in db_labels {
            for (ci, ch) in label.chars().enumerate() {
                let x = area.x + ci as u16;
                if x < area.x + y_axis_w as u16 {
                    if let Some(cell) = buf.cell_mut((x, ry)) {
                        cell.set_char(ch).set_fg(colors.muted);
                    }
                }
            }
        }
    }

    // X-Axis Frequency Labels (ISO standard octave centers)
    if show_axes && x_axis_h > 0 && plot_rect.width > 0 {
        let bottom_y = area.y + area.height - 1;
        let iso_markers: [(f32, &str); 10] = [
            (31.5, "31"),
            (63.0, "63"),
            (125.0, "125"),
            (250.0, "250"),
            (500.0, "500"),
            (1000.0, "1k"),
            (2000.0, "2k"),
            (4000.0, "4k"),
            (8000.0, "8k"),
            (16000.0, "16k"),
        ];

        let bands = &app.dsp.octave_analyzer.bands;
        for (f_target, label) in iso_markers {
            // Find closest band index
            if let Some((b_idx, _)) = bands.iter().enumerate().min_by(|(_, a), (_, b)| {
                (a.0 - f_target)
                    .abs()
                    .partial_cmp(&(b.0 - f_target).abs())
                    .unwrap()
            }) {
                let t = (b_idx as f32 + 0.5) / bands.len() as f32;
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
                            cell.set_char(ch).set_fg(colors.muted);
                        }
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
    let mode = app.stream_handle.get_channel_mode();
    let oct_str = app.dsp.octave_analyzer.fraction.name();
    let title = format!(" Octave RTA [{}] ", oct_str);

    let block = Block::default()
        .title(title)
        .borders(Borders::ALL)
        .border_style(Style::default().fg(colors.muted));

    let inner = block.inner(area);
    f.render_widget(block, area);

    if inner.width < 4 || inner.height < 2 {
        return;
    }

    let values_l = &app.dsp.octave_analyzer.values;
    let peaks_l = &app.dsp.octave_analyzer.peaks;
    let values_r = &app.dsp.octave_analyzer.values_r;
    let peaks_r = &app.dsp.octave_analyzer.peaks_r;

    if mode == ChannelMode::StereoSplit && inner.height >= 8 {
        let split = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
            .split(inner);

        render_single_octave(f, app, split[0], values_l, peaks_l, "[L]", app.show_axes);
        render_single_octave(f, app, split[1], values_r, peaks_r, "[R]", app.show_axes);
    } else {
        render_single_octave(f, app, inner, values_l, peaks_l, "", app.show_axes);
    }
}
