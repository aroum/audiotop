use super::{column_peak, peak_label};
use crate::app::App;
use crate::audio::stream::ChannelMode;
use crate::ui::braille::BrailleCanvas;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::Style;
use ratatui::widgets::{Block, Borders};
use ratatui::Frame;

fn render_single_spectrum(
    f: &mut Frame,
    app: &App,
    area: Rect,
    values: &[f32],
    peaks: &[f32],
    channel: usize,
    title_suffix: &str,
    show_axes: bool,
) {
    let colors = app.theme().ui_colors();
    if area.width < 4 || area.height < 2 {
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

    if show_axes {
        for db_level in [0.25, 0.5, 0.75] {
            let py = (ph as f32 * (1.0 - db_level)) as usize;
            for px in (0..pw).step_by(6) {
                canvas.set_pixel(px, py, colors.grid);
            }
        }
    }

    let mut peak_px: Option<(usize, usize)> = None;
    let mut peak_val_max = 0.0_f32;

    if !values.is_empty() {
        let mut prev_x = 0_isize;
        let mut prev_y = (ph - 1) as isize;

        for px in 0..pw {
            let val = column_peak(values, px, pw).clamp(0.0, 1.0);
            let py = ((1.0 - val) * (ph - 1) as f32) as isize;

            let color = app.color_at(val);

            for y in py..ph as isize {
                let col_val = 1.0 - (y as f32 / ph as f32);
                canvas.set_pixel(px, y as usize, app.color_at(col_val));
            }

            if px > 0 {
                canvas.draw_line(prev_x, prev_y, px as isize, py, color);
            }

            if app.dsp.spectrum_has_peak(channel) && val > peak_val_max {
                peak_val_max = val;
                peak_px = Some((px, py as usize));
            }

            if !peaks.is_empty() {
                let p_val = column_peak(peaks, px, pw).clamp(0.0, 1.0);
                let p_y = ((1.0 - p_val) * (ph - 1) as f32) as usize;
                if p_y < ph - 1 {
                    canvas.set_pixel(px, p_y, colors.warning);
                }
            }

            prev_x = px as isize;
            prev_y = py;
        }
    }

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

    if let Some((px, py)) = peak_px {
        let cx = px / 2;
        let cy = py / 4;
        if cy > 0 {
            let abs_x = plot_rect.x + cx as u16;
            let abs_y = plot_rect.y + (cy - 1) as u16;
            if let Some(cell) = buf.cell_mut((abs_x, abs_y)) {
                cell.set_char('▼').set_fg(colors.accent);
            }
        }
    }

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

    if show_axes && x_axis_h > 0 && plot_rect.width > 0 {
        let bottom_y = area.y + area.height - 1;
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
                        cell.set_char(ch).set_fg(colors.muted);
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
    let freq_display = if app.cursor_enabled {
        format!("Cursor:{:>5.0}Hz", app.cursor_frequency())
    } else {
        peak_label(app.dsp.dominant_freq)
    };

    let mode = app.stream_handle.get_channel_mode();
    let title = format!(" Spectrum [{}] ", freq_display);

    let block = Block::default()
        .title(title)
        .borders(Borders::ALL)
        .border_style(Style::default().fg(colors.muted));

    let inner = block.inner(area);
    f.render_widget(block, area);

    if inner.width < 4 || inner.height < 2 {
        return;
    }

    if mode == ChannelMode::StereoSplit && inner.height >= 8 {
        let split = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
            .split(inner);

        render_single_spectrum(
            f,
            app,
            split[0],
            &app.dsp.smoother.values,
            &app.dsp.smoother.peaks,
            0,
            "[L]",
            app.show_axes,
        );
        render_single_spectrum(
            f,
            app,
            split[1],
            &app.dsp.smoother_r.values,
            &app.dsp.smoother_r.peaks,
            1,
            "[R]",
            app.show_axes,
        );
    } else {
        render_single_spectrum(
            f,
            app,
            inner,
            &app.dsp.smoother.values,
            &app.dsp.smoother.peaks,
            0,
            "",
            app.show_axes,
        );
    }
}
