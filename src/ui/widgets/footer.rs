use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use ratatui::{layout::Rect, Frame};

use crate::app::{App, AppView};
use crate::audio::stream::ChannelMode;

pub fn render_footer(f: &mut Frame, app: &App, area: Rect) {
    let colors = app.theme().ui_colors();
    let key_style = Style::default()
        .fg(colors.accent)
        .add_modifier(Modifier::BOLD);
    let value_style = Style::default()
        .fg(colors.secondary)
        .add_modifier(Modifier::BOLD);

    let cursor = if app.cursor_enabled {
        format!("{:.0}Hz", app.cursor_frequency())
    } else {
        "OFF".to_string()
    };
    let pause = if app.is_paused { "Start" } else { "Pause" };

    let common = [
        ("S", "Settings", String::new()),
        ("Del", "Clear", String::new()),
        ("Space", pause, String::new()),
        (
            "+/-",
            "Gain",
            format!("{:>3}dB", format!("{:+.0}", app.dsp.gain_db)),
        ),
        ("A", "Axes", String::new()),
    ];
    let view = app.current_view;
    let history = matches!(
        view,
        AppView::Dashboard | AppView::Waterfall | AppView::Isometric
    );
    let frequency_plot = history || view == AppView::Spectrum;
    let fft_plot = frequency_plot || view == AppView::Octave;
    let mut hints = Vec::new();
    if view != AppView::Goniometer {
        let mode = if app.stream_handle.selected_pair_has_right() {
            app.stream_handle.get_channel_mode()
        } else {
            ChannelMode::LeftOnly
        };
        let short = match mode {
            ChannelMode::LeftOnly => "L",
            ChannelMode::RightOnly => "R",
            ChannelMode::StereoSplit => "S",
            ChannelMode::MonoMix => "L+R",
        };
        hints.push(("M", "Mode", short.to_string()));
    }
    if frequency_plot || view == AppView::Octave {
        hints.push(("C", "Cursor", cursor));
    }
    if fft_plot {
        hints.extend([
            ("W", "Window", app.dsp.window_type.name().to_string()),
            ("[]", "Block", app.block_size.to_string()),
        ]);
    }
    if history {
        hints.push(("{}", "Overlap", format!("{}%", app.dsp.overlap_percent)));
    }
    if frequency_plot {
        hints.push(("F", "Freq", app.dsp.freq_scale.name().to_string()));
    }
    if fft_plot {
        hints.push(("<>", "FFT", app.dsp.fft_size.to_string()));
    }
    if history {
        hints.push(("↑↓", "Time", format!("{}s", app.waterfall_duration_sec)));
    }
    match view {
        AppView::Oscilloscope => hints.extend([
            ("↑↓", "Time", String::new()),
            ("T", app.trigger_slope.name(), String::new()),
            ("Shift+↑↓", "lvl", format!("{:+.2}", app.trigger_level)),
        ]),
        AppView::Octave => hints.push((
            "O",
            "Octave",
            app.dsp.octave_analyzer.fraction.name().to_string(),
        )),
        _ => {}
    }

    let full_spans = |items: &[(&str, &str, String)]| {
        items
            .iter()
            .flat_map(|(key, label, value)| {
                let initial = key.len() == 1
                    && label
                        .get(..1)
                        .is_some_and(|first| first.eq_ignore_ascii_case(key));
                let (shortcut, label) = if initial {
                    (format!("[{key}]"), &label[1..])
                } else {
                    (format!("[{key}] "), *label)
                };
                let label = if value.is_empty() {
                    format!("{label} ")
                } else {
                    format!("{label}:")
                };
                let value = if value.is_empty() {
                    String::new()
                } else {
                    format!("{value} ")
                };
                [
                    Span::styled(shortcut, key_style),
                    Span::raw(label),
                    Span::styled(value, value_style),
                ]
            })
            .collect::<Vec<_>>()
    };

    let mut spans = full_spans(&common);
    if area.width < 100 {
        // Use the same compact prefix on every screen at this width.
        spans = common
            .iter()
            .flat_map(|(key, label, value)| {
                let suffix = match *key {
                    "Del" => format!(" {label} "),
                    "A" => format!("{} ", &label[1..]),
                    "+/-" => format!(" {value} "),
                    _ => " ".to_string(),
                };
                [
                    Span::styled(format!("[{key}]"), key_style),
                    Span::raw(suffix),
                ]
            })
            .collect();
    }
    let available = usize::from(area.width).saturating_sub(spans.iter().map(Span::width).sum());
    let full_context = full_spans(&hints);
    let short_hints: Vec<_> = hints
        .iter()
        .map(|(key, label, value)| {
            let label = match *label {
                "Window" => "Win",
                "Cursor" => "Cur",
                "Overlap" => "Ovl",
                "Block" => "Blk",
                "Octave" => "Oct",
                _ => label,
            };
            let value = match value.as_str() {
                "Blackman-Harris" => "BH",
                "Rectangular" => "Rect",
                "Hamming" => "Ham",
                "Linear" => "Lin",
                _ => value,
            };
            let key = if *key == "Shift+↑↓" {
                "⇧↑↓"
            } else {
                key
            };
            (key, label, value.to_string())
        })
        .collect();
    let short_context = full_spans(&short_hints);
    let fits = |context: &[Span]| context.iter().map(Span::width).sum::<usize>() <= available;
    if fits(&full_context) {
        spans.extend(full_context);
    } else if fits(&short_context) {
        spans.extend(short_context);
    } else {
        let mut compact: Vec<_> = short_hints
            .iter()
            .map(|(key, label, value)| {
                let suffix = match *key {
                    "T" => format!(" {label} "),
                    "⇧↑↓" => format!(" {label}:{value} "),
                    _ => " ".to_string(),
                };
                [
                    Span::styled(format!("[{key}]"), key_style),
                    Span::raw(suffix),
                ]
            })
            .collect();
        let used = compact.iter().flatten().map(Span::width).sum::<usize>();
        let mut spare = available.saturating_sub(used);
        // Keep useful values while there is room after reserving every shortcut.
        for key in ["M", "{}", "W", "[]", "↑↓", "C", "F", "<>", "O"] {
            if let Some((index, (_, _, value))) = short_hints
                .iter()
                .enumerate()
                .find(|(_, (hint, _, value))| *hint == key && !value.is_empty())
            {
                let suffix = Span::styled(format!(" {value} "), value_style);
                let extra = suffix.width() - 1;
                if extra <= spare {
                    compact[index][1] = suffix;
                    spare -= extra;
                }
            }
        }
        spans.extend(compact.into_iter().flatten());
    }
    let line = Line::from(spans);
    f.render_widget(Paragraph::new(line), area);
}
