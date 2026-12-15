use crate::app::{App, TRIGGER_LOOKBACK_SAMPLES};
use crate::audio::stream::ChannelMode;
use crate::dsp::waveform::Waveform;
use crate::ui::braille::BrailleCanvas;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::Style;
use ratatui::widgets::{Block, Borders};
use ratatui::Frame;
use serde::{Deserialize, Serialize};

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TriggerSlope {
    Rising,  // / Slope
    Falling, // \ Slope
    Off,     // Free run
}

impl TriggerSlope {
    pub fn next(&self) -> Self {
        match self {
            TriggerSlope::Rising => TriggerSlope::Falling,
            TriggerSlope::Falling => TriggerSlope::Off,
            TriggerSlope::Off => TriggerSlope::Rising,
        }
    }

    pub fn name(&self) -> &'static str {
        match self {
            TriggerSlope::Rising => "Rising",
            TriggerSlope::Falling => "Falling",
            TriggerSlope::Off => "Auto",
        }
    }
}

// Keep the newest armed crossing that leaves enough data for a complete sweep.
fn find_trigger(
    samples: &Waveform,
    latest: usize,
    channel: usize,
    slope: TriggerSlope,
    threshold: f32,
    gain: f32,
) -> Option<(usize, f32)> {
    let polarity = match slope {
        TriggerSlope::Rising => 1.0,
        TriggerSlope::Falling => -1.0,
        TriggerSlope::Off => return None,
    };
    let threshold = threshold * polarity;
    let hysteresis = 0.02;
    let first = latest.saturating_sub(TRIGGER_LOOKBACK_SAMPLES);
    let mut previous = samples.sample(first, channel) * gain * polarity;
    let mut armed = false;
    let mut trigger = None;
    for i in first + 1..=latest {
        let current = samples.sample(i, channel) * gain * polarity;
        armed |= previous < threshold - hysteresis;
        if armed && previous <= threshold && current > threshold {
            let frac = (threshold - previous) / (current - previous);
            trigger = Some((i - 1, frac));
            armed = false;
        }
        previous = current;
    }
    trigger
}

struct Sweep<'a> {
    samples: &'a Waveform,
    start: usize,
    fraction: f32,
    len: usize,
    window: usize,
    gain: f32,
}

impl Sweep<'_> {
    fn column(&self, x: usize, width: usize, channel: usize) -> (f32, f32) {
        let step = self.window as f32 / width as f32;
        let t = x as f32 * step + self.fraction;
        let index = self.start + t as usize;
        if step <= 2.0 {
            let next = (index + 1).min(self.samples.len() - 1);
            let a = self.samples.sample(index, channel);
            let b = self.samples.sample(next, channel);
            let value = a + (b - a) * t.fract();
            return (value, value);
        }

        // Represent the range covered by this column so narrow transients and
        // high-frequency peaks survive horizontal compression.
        let end = (self.start + (t + step).ceil() as usize).min(self.samples.len());
        self.samples.range_peaks(index..end, channel)
    }
}

fn time_label(seconds: f64, use_seconds: bool) -> String {
    let (value, units) = if use_seconds {
        (seconds, "s")
    } else {
        (seconds * 1000.0, "ms")
    };
    let number = format!("{value:.2}");
    format!(
        "{}{}",
        number.trim_end_matches('0').trim_end_matches('.'),
        units
    )
}

fn time_ticks(width: u16, duration: f64) -> Vec<(u16, String)> {
    let use_seconds = duration >= 1.0;
    let last = time_label(duration, use_seconds);
    let divisions = if width >= 36 {
        4
    } else if width >= 22 {
        2
    } else {
        1
    };
    let mut ticks = Vec::new();
    for tick in 0..=divisions {
        let fraction = tick as f64 / divisions as f64;
        let label = time_label(duration * fraction, use_seconds);
        let x = ((width - 1) as f64 * fraction).round() as u16;
        let start = x
            .saturating_sub(label.len() as u16 / 2)
            .min(width.saturating_sub(label.len() as u16));
        if tick == 0
            || tick == divisions
            || start + label.len() as u16 + 1 <= width - last.len() as u16
        {
            ticks.push((start, label));
        }
    }
    ticks
}

fn render_single_scope(
    f: &mut Frame,
    app: &App,
    area: Rect,
    sweep: &Sweep,
    duration: f64,
    channel: usize,
    title_suffix: &str,
    show_axes: bool,
) {
    let colors = app.theme().ui_colors();
    if area.width < 4 || area.height < 2 {
        return;
    }

    let (mut plot_rect, y_axis_w) = if show_axes && area.width > 8 {
        (
            Rect {
                x: area.x + 5,
                y: area.y,
                width: area.width - 5,
                height: area.height,
            },
            5,
        )
    } else {
        (area, 0)
    };

    let show_time = show_axes && plot_rect.width >= 12 && plot_rect.height >= 3;
    if show_time {
        plot_rect.height -= 1;
    }

    let mut canvas = BrailleCanvas::new(plot_rect.width as usize, plot_rect.height as usize);
    let pw = canvas.pixel_width;
    let ph = canvas.pixel_height;
    let mid_y = ph as isize / 2;

    // Draw central grid
    if show_axes {
        for x in (0..pw).step_by(4) {
            canvas.set_pixel(x, mid_y as usize, colors.grid);
        }
    }

    if sweep.len > 0 && pw > 0 {
        let to_y = |value: f32| {
            let scaled = (value * sweep.gain).clamp(-1.0, 1.0);
            let y = (mid_y as f32 - scaled * mid_y as f32 * 0.95).round() as isize;
            y.clamp(0, ph as isize - 1)
        };
        let mut previous: Option<(isize, isize)> = None;
        let visible_columns = (sweep.len * pw).div_ceil(sweep.window);
        for x in 0..visible_columns {
            let (min, max) = sweep.column(x, pw, channel);
            let (top, bottom) = (to_y(max), to_y(min));
            let color = app.color_at(min.abs().max(max.abs()) * sweep.gain);
            let px = x as isize;
            canvas.draw_line(px, top, px, bottom, color);

            if let Some((prev_top, prev_bottom)) = previous {
                // Join adjacent columns only where their ranges do not overlap.
                if prev_bottom < top {
                    canvas.draw_line(px - 1, prev_bottom, px, top, color);
                } else if bottom < prev_top {
                    canvas.draw_line(px - 1, prev_top, px, bottom, color);
                }
            }
            previous = Some((top, bottom));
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

    // Render left-side Y labels
    if show_axes && y_axis_w > 0 {
        let y_labels = [
            (area.y, "+1.0"),
            (area.y + plot_rect.height / 2, " 0.0"),
            (area.y + plot_rect.height.saturating_sub(1), "-1.0"),
        ];

        for (ry, label) in y_labels {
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

    if show_time {
        for (start, label) in time_ticks(plot_rect.width, duration) {
            buf.set_string(
                plot_rect.x + start,
                plot_rect.bottom(),
                label,
                Style::default().fg(colors.muted),
            );
        }
    }

    // Render Side Trigger Marker (Triangle pointing inwards: '▶')
    if app.trigger_slope != TriggerSlope::Off && plot_rect.height > 0 {
        let trig_rel = (1.0 - app.trigger_level.clamp(-1.0, 1.0)) * 0.5;
        let trig_row =
            area.y + (trig_rel * (plot_rect.height.saturating_sub(1)) as f32).round() as u16;
        let trig_x = plot_rect.x;
        if let Some(cell) = buf.cell_mut((trig_x, trig_row)) {
            cell.set_char('▶').set_fg(colors.accent);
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
    let sr = f64::from(app.stream_handle.sample_rate.max(1));
    let duration = app.waveform_size as f64 / sr;
    let mode = app.stream_handle.get_channel_mode();
    let block = Block::default()
        .title(" Oscilloscope ")
        .borders(Borders::ALL)
        .border_style(Style::default().fg(colors.muted));

    let inner = block.inner(area);
    f.render_widget(block, area);

    if inner.width < 4 || inner.height < 2 {
        return;
    }

    let samples = &app.waveform;
    let len = app.waveform_size.min(samples.len());
    let latest = samples.len() - len;
    let gain = 10.0_f32.powf(app.dsp.gain_db / 20.0);
    let trigger = |channel| {
        find_trigger(
            samples,
            latest,
            channel,
            app.trigger_slope,
            app.trigger_level,
            gain,
        )
    };
    let (start, fraction) = if len == 0 {
        (0, 0.0)
    } else {
        trigger(0)
            .or_else(|| {
                if mode == ChannelMode::StereoSplit {
                    trigger(1)
                } else {
                    None
                }
            })
            .unwrap_or((latest, 0.0))
    };
    let sweep = Sweep {
        samples,
        start,
        fraction,
        len,
        window: app.waveform_size,
        gain,
    };

    if mode == ChannelMode::StereoSplit && inner.height >= 6 {
        let split = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
            .split(inner);

        render_single_scope(
            f,
            app,
            split[0],
            &sweep,
            duration,
            0,
            "[Ch L]",
            app.show_axes,
        );
        render_single_scope(
            f,
            app,
            split[1],
            &sweep,
            duration,
            1,
            "[Ch R]",
            app.show_axes,
        );
    } else {
        render_single_scope(f, app, inner, &sweep, duration, 0, "", app.show_axes);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trigger_uses_recent_crossing_at_display_gain() {
        let mut samples = Waveform::default();
        samples.append(&[-1.0, 1.0, -1.0, 1.0, -1.0, 1.0, -1.0, 1.0], &[0.0; 8], 8);
        assert_eq!(
            find_trigger(&samples, 6, 0, TriggerSlope::Rising, 0.5, 2.0),
            Some((4, 0.625))
        );
        assert_eq!(
            find_trigger(&samples, 6, 0, TriggerSlope::Falling, 0.5, 2.0),
            Some((5, 0.375))
        );
        assert_eq!(
            find_trigger(&samples, 6, 1, TriggerSlope::Rising, 0.5, 2.0),
            None
        );
    }

    #[test]
    fn time_axis_labels_fit_and_show_full_duration() {
        for (duration, first, last) in [(0.001, "0ms", "1ms"), (10.0, "0s", "10s")] {
            for width in [12, 24, 40] {
                let ticks = time_ticks(width, duration);
                assert_eq!(ticks.first().unwrap().1, first);
                assert_eq!(ticks.last().unwrap().1, last);
                for pair in ticks.windows(2) {
                    assert!(pair[0].0 + pair[0].1.len() as u16 <= pair[1].0);
                }
                let (x, label) = ticks.last().unwrap();
                assert_eq!(*x + label.len() as u16, width);
            }
        }
    }

    #[test]
    fn compressed_scope_preserves_transients_between_columns() {
        let mut samples = Waveform::default();
        let mut left = [0.0; 32];
        let mut right = [0.0; 32];
        (left[5], right[5]) = (0.8, -0.5);
        (left[11], right[11]) = (-0.6, 0.25);
        samples.append(&left, &right, 32);
        let sweep = Sweep {
            samples: &samples,
            start: 0,
            fraction: 0.0,
            len: 32,
            window: 32,
            gain: 1.0,
        };
        assert_eq!(sweep.column(0, 2, 0), (-0.6, 0.8));
        assert_eq!(sweep.column(0, 2, 1), (-0.5, 0.25));
        assert_eq!(sweep.column(1, 2, 0), (0.0, 0.0));
    }
}
