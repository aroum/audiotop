use crate::app::{App, AppView};
use crate::ui::braille::BrailleCanvas;
use crate::ui::theme::UiColors;
use ratatui::layout::{Alignment, Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::{Block, Borders};
use ratatui::Frame;

const METER_FLOOR_DB: f32 = -60.0;

fn render_level_meter(
    f: &mut Frame,
    area: Rect,
    label: char,
    rms_db: f32,
    peak_db: f32,
    gain_db: f32,
    colors: &UiColors,
) {
    const FILL: [char; 9] = ['·', '▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
    let rows = area.height.saturating_sub(1);
    let scale = |db: f32| ((db + gain_db - METER_FLOOR_DB) / -METER_FLOOR_DB).clamp(0.0, 1.0);
    let fill = (scale(rms_db) * f32::from(rows) * 8.0).round() as u32;
    let peak = (scale(peak_db) * f32::from(rows)).ceil() as u16;
    let buf = f.buffer_mut();

    for row in 0..rows {
        let from_bottom = rows - row - 1;
        let level = fill.saturating_sub(u32::from(from_bottom) * 8).min(8) as usize;
        let db = METER_FLOOR_DB * (1.0 - f32::from(from_bottom + 1) / f32::from(rows));
        let color = if db >= -3.0 {
            colors.warning
        } else if db >= -12.0 {
            colors.accent
        } else {
            colors.secondary
        };
        let is_peak = peak == from_bottom + 1;
        let (glyph, color) = match (level, is_peak) {
            (0, false) => (FILL[0], colors.grid),
            (0, true) => ('─', colors.accent),
            (_, true) => (FILL[level], colors.accent),
            (_, false) => (FILL[level], color),
        };
        for x in area.x..area.right() {
            if let Some(cell) = buf.cell_mut((x, area.y + row)) {
                cell.set_char(glyph).set_fg(color);
            }
        }
    }

    if let Some(cell) = buf.cell_mut((area.x + (area.width - 1) / 2, area.y + rows)) {
        cell.set_char(label).set_fg(colors.muted);
    }
}

pub fn render(f: &mut Frame, app: &App, area: Rect) {
    let colors = app.theme().ui_colors();
    let block = Block::default()
        .title(" Goniometer ")
        .title(
            Line::styled(
                format!(" {} ", app.channel_mode_label(AppView::Goniometer)),
                Style::default().fg(colors.accent),
            )
            .alignment(Alignment::Right),
        )
        .borders(Borders::ALL)
        .border_style(Style::default().fg(colors.muted));

    let inner = block.inner(area);
    f.render_widget(block, area);

    if inner.width < 10 || inner.height < 6 {
        return;
    }

    let bar_width = if inner.width >= 24 { 2 } else { 1 };
    let left = Rect::new(inner.x, inner.y, bar_width, inner.height);
    let right = Rect::new(left.right() + 1, inner.y, bar_width, inner.height);
    render_level_meter(
        f,
        left,
        'L',
        app.dsp.current_rms_db_l,
        app.dsp.current_peak_db_l,
        app.dsp.gain_db,
        &colors,
    );
    render_level_meter(
        f,
        right,
        'R',
        app.dsp.current_rms_db_r,
        app.dsp.current_peak_db_r,
        app.dsp.gain_db,
        &colors,
    );

    let content_x = right.right() + 1;
    let content = Rect::new(content_x, inner.y, inner.right() - content_x, inner.height);

    // Split layout: Top for Goniometer (Vectorscope), Bottom for Correlation & Balance Meters
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Min(4),    // Vectorscope Braille circle/semi-circle
            Constraint::Length(3), // Correlation & Balance bars (2 lines)
        ])
        .split(content);

    // 1. Render Goniometer / Vectorscope on BrailleCanvas
    let gonio_rect = chunks[0];
    let mut canvas = BrailleCanvas::new(gonio_rect.width as usize, gonio_rect.height as usize);
    let pw = canvas.pixel_width;
    let ph = canvas.pixel_height;

    let center_x = pw as f32 / 2.0;
    let center_y = ph as f32 / 2.0;
    let radius = (center_x.min(center_y) * 0.95).max(1.0);

    if app.show_axes {
        // Draw reference circle (0 dBFS / 1.0 peak boundary)
        let num_circle_pts = ((2.0 * std::f32::consts::PI * radius) * 1.5)
            .ceil()
            .max(64.0) as usize;
        for i in 0..num_circle_pts {
            let angle = (i as f32 / num_circle_pts as f32) * 2.0 * std::f32::consts::PI;
            let px = center_x + radius * angle.cos();
            let py = center_y + radius * angle.sin();
            if px >= 0.0 && px < pw as f32 && py >= 0.0 && py < ph as f32 {
                canvas.set_pixel(px as usize, py as usize, colors.grid);
            }
        }

        // Draw center crosshair (Mid vertical, Side horizontal)
        for dx in -(radius as isize)..=(radius as isize) {
            let px = (center_x as isize + dx) as usize;
            let py = center_y as usize;
            if px < pw && py < ph && dx % 4 == 0 {
                canvas.set_pixel(px, py, colors.grid);
            }
        }
        for dy in -(radius as isize)..=(radius as isize) {
            let px = center_x as usize;
            let py = (center_y as isize + dy) as usize;
            if px < pw && py < ph && dy % 2 == 0 {
                canvas.set_pixel(px, py, colors.grid);
            }
        }

        // Draw diagonal polar axes (+45° Left, -45° Right)
        let diag_steps = (radius * std::f32::consts::FRAC_1_SQRT_2) as isize;
        for d in -diag_steps..=diag_steps {
            if d % 4 == 0 {
                let px = (center_x as isize + d) as usize;
                let py1 = (center_y as isize + d) as usize;
                let py2 = (center_y as isize - d) as usize;
                if px < pw && py1 < ph {
                    canvas.set_pixel(px, py1, colors.grid);
                }
                if px < pw && py2 < ph {
                    canvas.set_pixel(px, py2, colors.grid);
                }
            }
        }
    }

    // Plot real-time phase points (X = Side, Y = Mid)
    let gain_linear = 10.0_f32.powf(app.dsp.gain_db / 20.0);
    for &(x, y) in &app.dsp.goniometer_points {
        let mag = (x * x + y * y).sqrt() * gain_linear;
        let px = center_x + (x * gain_linear * radius).clamp(-radius, radius);
        let py = center_y - (y * gain_linear * radius).clamp(-radius, radius); // Invert Y (Mid is up)

        if px >= 0.0 && px < pw as f32 && py >= 0.0 && py < ph as f32 {
            let color = app.color_at(mag.clamp(0.0, 1.0));
            canvas.set_pixel(px as usize, py as usize, color);
        }
    }

    // Render Braille canvas to ratatui buffer
    let buf = f.buffer_mut();
    for cy in 0..gonio_rect.height as usize {
        for cx in 0..gonio_rect.width as usize {
            let (ch, color) = canvas.get_char(cx, cy);
            let cell = buf.cell_mut((gonio_rect.x + cx as u16, gonio_rect.y + cy as u16));
            if let Some(cell) = cell {
                cell.set_char(ch).set_fg(color);
            }
        }
    }

    // 2. Absolute Direct-Cell Alignment of Meters with Goniometer Center
    let meter_rect = chunks[1];
    let center_col_x = content.x + content.width / 2; // Exact horizontal center cell

    let half_bar = 20_u16
        .min((content.width.saturating_sub(44)) / 2)
        .max(6)
        .min(content.right() - center_col_x - 1);
    let bar_start_x = center_col_x.saturating_sub(half_bar);
    let bar_end_x = center_col_x + half_bar;
    let bar_total_cells = (bar_end_x - bar_start_x) as usize; // Always even count around center_col_x

    let corr = app.dsp.phase_correlation; // -1.0 .. +1.0
    let bal = app.dsp.stereo_balance; // -1.0 .. +1.0

    let corr_pos_rel = if (corr - 1.0).abs() < 0.005 {
        bar_total_cells as u16
    } else {
        (((corr + 1.0) / 2.0) * bar_total_cells as f32).round() as u16
    };
    let corr_marker_x = bar_start_x + corr_pos_rel.min(bar_total_cells as u16);

    let bal_pos_rel = if bal.abs() < 0.005 {
        half_bar
    } else {
        (((bal + 1.0) / 2.0) * bar_total_cells as f32).round() as u16
    };
    let bal_marker_x = bar_start_x + bal_pos_rel.min(bar_total_cells as u16);

    let corr_color = if corr > 0.3 {
        colors.secondary
    } else if corr >= 0.0 {
        colors.accent
    } else {
        colors.warning
    };

    // Row 0: Phase Correlation
    let row0_y = meter_rect.y;
    // Prefix: "Phase Corr:   -1 " right-aligned to bar_start_x
    let prefix0 = "Phase Corr:   -1 ";
    let prefix0_start = bar_start_x
        .saturating_sub(prefix0.len() as u16)
        .max(content.x);
    for (i, ch) in prefix0.chars().enumerate() {
        let x = prefix0_start + i as u16;
        if x < bar_start_x {
            if let Some(cell) = buf.cell_mut((x, row0_y)) {
                let color = if ch == '-' || ch == '1' {
                    colors.warning
                } else {
                    colors.muted
                };
                cell.set_char(ch).set_fg(color);
            }
        }
    }

    // Bar 0
    for x in bar_start_x..=bar_end_x {
        if let Some(cell) = buf.cell_mut((x, row0_y)) {
            if x == corr_marker_x {
                cell.set_char('◆')
                    .set_fg(corr_color)
                    .set_style(Style::default().add_modifier(Modifier::BOLD));
            } else if x == center_col_x {
                cell.set_char('┼').set_fg(colors.muted);
            } else {
                cell.set_char('─').set_fg(colors.grid);
            }
        }
    }

    // Suffix 0: " +1 (+0.85)"
    let suffix0 = format!(" +1  ({:>+5.2})", corr);
    for (i, ch) in suffix0.chars().enumerate() {
        let x = bar_end_x + 1 + i as u16;
        if x < content.x + content.width {
            if let Some(cell) = buf.cell_mut((x, row0_y)) {
                let color = if i < 4 { colors.secondary } else { corr_color };
                cell.set_char(ch).set_fg(color);
            }
        }
    }

    // Row 1: Pan Balance
    let row1_y = meter_rect.y + 1;
    // Prefix: "Pan Balance:   L " right-aligned to bar_start_x
    let prefix1 = "Pan Balance:   L ";
    let prefix1_start = bar_start_x
        .saturating_sub(prefix1.len() as u16)
        .max(content.x);
    for (i, ch) in prefix1.chars().enumerate() {
        let x = prefix1_start + i as u16;
        if x < bar_start_x {
            if let Some(cell) = buf.cell_mut((x, row1_y)) {
                let color = if ch == 'L' {
                    colors.secondary
                } else {
                    colors.muted
                };
                cell.set_char(ch).set_fg(color);
            }
        }
    }

    // Bar 1
    for x in bar_start_x..=bar_end_x {
        if let Some(cell) = buf.cell_mut((x, row1_y)) {
            if x == bal_marker_x {
                let m_color = if bal > 0.005 {
                    colors.accent
                } else {
                    colors.secondary
                };
                cell.set_char('●')
                    .set_fg(m_color)
                    .set_style(Style::default().add_modifier(Modifier::BOLD));
            } else if x == center_col_x {
                cell.set_char('┼').set_fg(colors.muted);
            } else {
                cell.set_char('─').set_fg(colors.grid);
            }
        }
    }

    // Suffix 1: Pan balance percentage, e.g. "  R  (  0% )", "  R  ( 25%L)", "  R  ( 30%R)"
    let bal_pct = (bal * 100.0).round() as i32;
    let bal_str = if bal_pct == 0 {
        "  0% ".to_string()
    } else if bal_pct < 0 {
        format!("{:>3}%L", bal_pct.abs())
    } else {
        format!("{:>3}%R", bal_pct)
    };
    let suffix1 = format!("  R  ({})", bal_str);
    for (i, ch) in suffix1.chars().enumerate() {
        let x = bar_end_x + 1 + i as u16;
        if x < content.x + content.width {
            if let Some(cell) = buf.cell_mut((x, row1_y)) {
                let color = if i < 4 {
                    colors.accent
                } else if bal_pct == 0 {
                    colors.muted
                } else if bal_pct < 0 {
                    colors.secondary
                } else {
                    colors.accent
                };
                cell.set_char(ch).set_fg(color);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::{backend::TestBackend, Terminal};

    #[test]
    fn level_meters_show_independent_channels_and_peaks() {
        let mut terminal = Terminal::new(TestBackend::new(4, 7)).unwrap();
        let colors = crate::ui::theme::ColorTheme::Terminal.ui_colors();
        terminal
            .draw(|frame| {
                render_level_meter(
                    frame,
                    Rect::new(0, 0, 1, 7),
                    'L',
                    -50.0,
                    -30.0,
                    20.0,
                    &colors,
                );
                render_level_meter(
                    frame,
                    Rect::new(2, 0, 1, 7),
                    'R',
                    -100.0,
                    -100.0,
                    20.0,
                    &colors,
                );
            })
            .unwrap();
        let buffer = terminal.backend().buffer();
        assert_eq!(buffer[(0, 6)].symbol(), "L");
        assert_eq!(buffer[(2, 6)].symbol(), "R");
        assert_eq!(buffer[(0, 5)].symbol(), "█");
        assert_eq!(buffer[(0, 1)].symbol(), "─");
        assert!((0..6).all(|row| buffer[(2, row)].symbol() == "·"));
    }
}
