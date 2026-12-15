use super::column_peak;
use crate::app::App;
use crate::audio::stream::ChannelMode;
use crate::dsp::SPECTROGRAM_ROWS_PER_SECOND;
use crate::ui::braille::BrailleCanvas;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::Style;
use ratatui::widgets::{Block, Borders};
use ratatui::Frame;

fn render_single_isometric(
    f: &mut Frame,
    app: &App,
    area: Rect,
    right: bool,
    title_suffix: &str,
    show_axes: bool,
) {
    let colors = app.theme().ui_colors();
    if area.width < 4 || area.height < 4 {
        return;
    }

    let (plot_rect, x_axis_h) = if show_axes && area.height > 4 {
        (
            Rect {
                x: area.x,
                y: area.y,
                width: area.width,
                height: area.height - 1,
            },
            1,
        )
    } else {
        (area, 0)
    };

    let mut canvas = BrailleCanvas::new(plot_rect.width as usize, plot_rect.height as usize);
    let pw = canvas.pixel_width;
    let ph = canvas.pixel_height;

    let num_layers = 40.min(app.waterfall_duration_sec * SPECTROGRAM_ROWS_PER_SECOND);
    let scroll_phase = app.dsp.spectrogram_scroll_phase(
        num_layers,
        app.waterfall_duration_sec,
        app.stream_handle.sample_rate,
    );
    let depth_height = ph as f32 * 0.6;
    let max_ribbon_height = ph as f32 * 0.35;

    for layer_i in 0..num_layers {
        let t_depth = (layer_i as f32 + 1.0 - scroll_phase) / num_layers as f32;
        let slice = app
            .dsp
            .spectrogram_row(layer_i, num_layers, app.waterfall_duration_sec, right);

        let offset_x = ((1.0 - t_depth) * (pw as f32 * 0.25)) as isize;
        let base_y = (ph as f32 * 0.95 - (1.0 - t_depth) * depth_height) as isize;
        let layer_width = pw as isize - (pw as f32 * 0.25) as isize;

        let mut prev_px = offset_x;
        let mut prev_py = base_y;

        for ix in (0..layer_width).step_by(2) {
            let val = app.dsp.spectrogram_level(column_peak(
                &slice,
                ix as usize / 2,
                (layer_width as usize).div_ceil(2),
            ));

            let px = offset_x + ix;
            let py = base_y - (val * max_ribbon_height) as isize;

            let color = app.theme().waterfall_color(app.color_at(val), t_depth);

            if ix > 0 {
                canvas.draw_line(prev_px, prev_py, px, py, color);
            } else {
                canvas.set_pixel(px as usize, py as usize, color);
            }

            prev_px = px;
            prev_py = py;
        }

        if app.cursor_enabled {
            let cur_ix = (app.cursor_pos * (layer_width - 1) as f32).round() as isize;
            let px = offset_x + cur_ix;
            let py = base_y;
            if px >= 0 && (px as usize) < pw && py >= 0 && (py as usize) < ph {
                canvas.set_pixel(px as usize, py as usize, colors.accent);
            }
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
    let mode = app.stream_handle.get_channel_mode();
    let block = Block::default()
        .title(" 3D Waterfall (Isometric) ")
        .borders(Borders::ALL)
        .border_style(Style::default().fg(colors.muted));

    let inner = block.inner(area);
    f.render_widget(block, area);

    if inner.width < 4 || inner.height < 4 {
        return;
    }

    if mode == ChannelMode::StereoSplit && inner.height >= 12 {
        let split = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
            .split(inner);

        render_single_isometric(f, app, split[0], false, "[L]", app.show_axes);
        render_single_isometric(f, app, split[1], true, "[R]", app.show_axes);
    } else {
        render_single_isometric(
            f,
            app,
            inner,
            mode == ChannelMode::RightOnly,
            "",
            app.show_axes,
        );
    }
}
