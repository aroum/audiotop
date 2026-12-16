use crate::app::{App, AppView};
use anyhow::Result;
use crossterm::event::{
    self, Event, KeyCode, KeyEventKind, KeyModifiers, MouseEvent, MouseEventKind,
};
use ratatui::layout::Rect;
use std::time::Instant;

pub fn handle_events(app: &mut App, next_frame: Instant, area: Rect) -> Result<()> {
    while event::poll(next_frame.saturating_duration_since(Instant::now()))? {
        handle_event(app, event::read()?, area);
        if app.should_quit || Instant::now() >= next_frame {
            break;
        }
    }
    Ok(())
}

fn handle_event(app: &mut App, event: Event, area: Rect) {
    match event {
        Event::Key(key) => {
            if key.kind == KeyEventKind::Press {
                if matches!(key.code, KeyCode::Delete | KeyCode::Backspace) {
                    app.clear_graph_history();
                    return;
                }
                if app.show_device_modal {
                    let total_pairs = app.modal_pair_count();

                    match key.code {
                        KeyCode::Esc
                        | KeyCode::Char('s')
                        | KeyCode::Char('S')
                        | KeyCode::Char('d') => {
                            app.cancel_device_modal();
                        }
                        KeyCode::Up | KeyCode::Char('k') => {
                            app.select_modal_device(
                                app.device_modal_selected.unwrap_or(0).saturating_sub(1),
                            );
                        }
                        KeyCode::Down | KeyCode::Char('j') => {
                            app.select_modal_device(
                                app.device_modal_selected.map_or(0, |row| row + 1),
                            );
                        }
                        KeyCode::Left | KeyCode::Char('h') => {
                            if app.pair_modal_selected > 0 {
                                app.pair_modal_selected -= 1;
                            } else {
                                app.pair_modal_selected = total_pairs.saturating_sub(1);
                            }
                        }
                        KeyCode::Right | KeyCode::Char('l') => {
                            app.pair_modal_selected = (app.pair_modal_selected + 1) % total_pairs;
                        }
                        KeyCode::Char('m') => {
                            app.mode_modal_selected = app.mode_modal_selected.next();
                        }
                        KeyCode::Char('i') | KeyCode::Char('I') => {
                            app.modal_interpolate = !app.modal_interpolate;
                        }
                        KeyCode::Char(c @ '1'..='9') => {
                            let pair_num = c.to_digit(10).unwrap_or(1) as usize;
                            if pair_num <= total_pairs {
                                app.pair_modal_selected = pair_num - 1;
                            }
                        }
                        KeyCode::Char('b') | KeyCode::Char('B') => {
                            app.transparent = !app.transparent;
                        }
                        KeyCode::Char('c') | KeyCode::Char('C') => {
                            app.cycle_theme(
                                key.code == KeyCode::Char('C')
                                    || key.modifiers.contains(KeyModifiers::SHIFT),
                            );
                        }
                        KeyCode::Enter => {
                            app.apply_device_modal();
                        }
                        _ => {}
                    }
                    return;
                }

                // Global Shortcuts: 1..7 for views
                match key.code {
                    KeyCode::Char('q') | KeyCode::Esc => {
                        app.save_config();
                        app.should_quit = true;
                    }
                    KeyCode::Char('1') => app.current_view = AppView::Dashboard,
                    KeyCode::Char('2') => app.current_view = AppView::Oscilloscope,
                    KeyCode::Char('3') => app.current_view = AppView::Spectrum,
                    KeyCode::Char('4') => app.current_view = AppView::Octave,
                    KeyCode::Char('5') => app.current_view = AppView::Waterfall,
                    KeyCode::Char('6') => app.current_view = AppView::Isometric,
                    KeyCode::Char('7') => app.current_view = AppView::Goniometer,
                    KeyCode::BackTab => {
                        app.current_view = app.current_view.prev();
                    }
                    KeyCode::Tab => {
                        if key.modifiers.contains(KeyModifiers::SHIFT) {
                            app.current_view = app.current_view.prev();
                        } else {
                            app.current_view = app.current_view.next();
                        }
                    }

                    // Audio Device & Settings modal: 's' / 'S' (or 'd')
                    KeyCode::Char('s') | KeyCode::Char('S') | KeyCode::Char('d') => {
                        app.open_device_modal();
                    }
                    // Channel mode cycling (Stereo -> Left -> Right -> Mono)
                    KeyCode::Char('m') => {
                        if app.current_view != AppView::Goniometer {
                            app.cycle_channel_mode();
                        }
                    }

                    // Octave fraction cycling (1/1 -> 1/3 -> 1/6 -> 1/12)
                    KeyCode::Char('o') => {
                        app.cycle_octave_fraction();
                    }

                    // Oscilloscope Trigger Slope cycling
                    KeyCode::Char('t') => {
                        app.cycle_trigger_slope();
                    }

                    // Toggle Cursor on/off: 'c' (or 'x')
                    KeyCode::Char('c') | KeyCode::Char('x') => {
                        app.toggle_cursor();
                    }

                    // Move Cursor left/right
                    KeyCode::Left => {
                        let step = if key.modifiers.contains(KeyModifiers::SHIFT) {
                            5
                        } else {
                            1
                        };
                        app.move_cursor(-step, area);
                    }
                    KeyCode::Right => {
                        let step = if key.modifiers.contains(KeyModifiers::SHIFT) {
                            5
                        } else {
                            1
                        };
                        app.move_cursor(step, area);
                    }

                    // Up/Down: Time Window Zoom or Shift+Up/Down for Oscilloscope Trigger Level
                    KeyCode::Up => {
                        if app.current_view == AppView::Oscilloscope
                            && key.modifiers.contains(KeyModifiers::SHIFT)
                        {
                            app.adjust_trigger(0.05);
                        } else {
                            app.increase_history_or_zoom();
                        }
                    }
                    KeyCode::Down => {
                        if app.current_view == AppView::Oscilloscope
                            && key.modifiers.contains(KeyModifiers::SHIFT)
                        {
                            app.adjust_trigger(-0.05);
                        } else {
                            app.decrease_history_or_zoom();
                        }
                    }

                    // FFT size adjustment with < and > (or , / .)
                    KeyCode::Char('<') | KeyCode::Char(',') => {
                        app.dsp.prev_fft_size();
                        app.save_config();
                    }
                    KeyCode::Char('>') | KeyCode::Char('.') => {
                        app.dsp.next_fft_size();
                        app.save_config();
                    }

                    // Block size adjustment with [ and ]
                    KeyCode::Char('[') => {
                        app.decrease_block_size();
                    }
                    KeyCode::Char(']') => {
                        app.increase_block_size();
                    }

                    KeyCode::Char('{') => app.adjust_overlap(false),
                    KeyCode::Char('}') => app.adjust_overlap(true),

                    // Gain step
                    KeyCode::Char('+') | KeyCode::Char('=') => {
                        let step = if key.modifiers.contains(KeyModifiers::SHIFT) {
                            6.0
                        } else {
                            2.0
                        };
                        app.adjust_gain(step);
                    }
                    KeyCode::Char('-') | KeyCode::Char('_') => {
                        let step = if key.modifiers.contains(KeyModifiers::SHIFT) {
                            6.0
                        } else {
                            2.0
                        };
                        app.adjust_gain(-step);
                    }

                    // Toggle axes
                    KeyCode::Char('a') => {
                        app.toggle_axes();
                    }

                    // DSP Controls
                    KeyCode::Char('f') => {
                        app.cycle_frequency_scale();
                    }
                    KeyCode::Char('F') => {
                        app.dsp.next_fft_size();
                    }
                    KeyCode::Char('w') => {
                        app.dsp.cycle_window();
                        app.save_config();
                    }

                    KeyCode::Char(' ') => {
                        app.is_paused = !app.is_paused;
                    }

                    _ => {}
                }
            }
        }
        Event::Mouse(mouse_event) => {
            handle_mouse_event(app, mouse_event, area);
        }
        _ => {}
    }
}

fn handle_mouse_event(app: &mut App, mouse: MouseEvent, area: Rect) {
    if app.show_device_modal {
        use crate::ui::views::device_modal;
        match mouse.kind {
            MouseEventKind::Down(crossterm::event::MouseButton::Left) => {
                device_modal::click(app, area, mouse.column, mouse.row);
            }
            MouseEventKind::ScrollUp | MouseEventKind::ScrollDown => {
                device_modal::scroll_devices(
                    app,
                    area,
                    mouse.column,
                    mouse.row,
                    mouse.kind == MouseEventKind::ScrollUp,
                );
            }
            _ => {}
        }
        return;
    }
    match mouse.kind {
        MouseEventKind::ScrollUp => {
            if app.current_view == AppView::Oscilloscope
                && mouse.modifiers.contains(KeyModifiers::SHIFT)
            {
                app.adjust_trigger(0.05);
            } else {
                app.adjust_gain(2.0);
            }
        }
        MouseEventKind::ScrollDown => {
            if app.current_view == AppView::Oscilloscope
                && mouse.modifiers.contains(KeyModifiers::SHIFT)
            {
                app.adjust_trigger(-0.05);
            } else {
                app.adjust_gain(-2.0);
            }
        }
        MouseEventKind::Down(crossterm::event::MouseButton::Left) => {
            if let Some(view) = crate::ui::tab_at(app, area, mouse.column, mouse.row) {
                app.current_view = view;
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::{KeyEvent, MouseButton};
    use ratatui::{backend::TestBackend, buffer::Buffer, Terminal};

    use crate::audio::{
        devices::AudioDeviceInfo,
        stream::{AudioStreamHandle, ChannelMode},
    };
    use crate::config::AppConfig;

    const WIDE: Rect = Rect::new(0, 0, 220, 44);
    const NARROW: Rect = Rect::new(0, 0, 80, 44);

    fn app() -> App {
        let mut app = App::new(
            None,
            AudioStreamHandle::for_test(),
            2048,
            None,
            AppConfig::default(),
        );
        app.available_devices = [("Test input", true), ("Disconnected input", false)]
            .into_iter()
            .enumerate()
            .map(|(id, (name, is_default))| AudioDeviceInfo {
                device: None,
                id,
                name: name.to_string(),
                channels: 4,
                is_default,
            })
            .collect();
        app
    }

    fn key(app: &mut App, area: Rect, code: KeyCode, modifiers: KeyModifiers) {
        handle_event(app, Event::Key(KeyEvent::new(code, modifiers)), area);
    }

    fn click(app: &mut App, area: Rect, column: u16, row: u16) {
        handle_event(
            app,
            Event::Mouse(MouseEvent {
                kind: MouseEventKind::Down(MouseButton::Left),
                column,
                row,
                modifiers: KeyModifiers::NONE,
            }),
            area,
        );
    }

    fn render(app: &App, area: Rect) -> Buffer {
        let mut terminal = Terminal::new(TestBackend::new(area.width, area.height)).unwrap();
        terminal
            .draw(|frame| crate::ui::render_ui(frame, app))
            .unwrap();
        terminal.backend().buffer().clone()
    }

    fn row(buffer: &Buffer, y: u16) -> String {
        (0..buffer.area.width)
            .map(|x| buffer[(x, y)].symbol())
            .collect()
    }

    fn click_label(app: &mut App, area: Rect, label: &str) {
        let buffer = render(app, area);
        let (x, y) = (0..area.height)
            .find_map(|y| {
                let text = row(&buffer, y);
                text.find(label)
                    .map(|offset| (text[..offset].chars().count() as u16, y))
            })
            .unwrap_or_else(|| panic!("missing visible label {label:?}"));
        click(app, area, x, y);
    }

    #[test]
    fn settings_clicks_select_options_and_apply_or_cancel() {
        let mut app = app();
        key(&mut app, WIDE, KeyCode::Char('s'), KeyModifiers::NONE);
        assert!(app.show_device_modal);
        click_label(&mut app, WIDE, "Disconnected input");
        assert_eq!(app.device_modal_selected, Some(1));
        click_label(&mut app, WIDE, "[2] In 3-4");
        assert_eq!(app.pair_modal_selected, 1);
        click_label(&mut app, WIDE, "[ACTIVE]");
        assert_eq!(app.device_modal_selected, Some(0));
        click_label(&mut app, WIDE, "[1] In 1-2");
        click_label(&mut app, WIDE, " Left ");
        click_label(&mut app, WIDE, "Viridis");
        click_label(&mut app, WIDE, "[ON] Transparent");
        click_label(&mut app, WIDE, "[OFF] Discrete");
        assert_eq!(app.mode_modal_selected, ChannelMode::LeftOnly);
        assert_eq!(app.theme().name(), "Viridis");
        assert!(app.transparent);
        assert!(!app.modal_interpolate);
        assert!(app.dsp.interpolate);

        click_label(&mut app, WIDE, "Apply & Close");
        assert!(!app.show_device_modal);
        assert_eq!(app.stream_handle.get_channel_mode(), ChannelMode::LeftOnly);
        assert!(!app.dsp.interpolate);

        key(&mut app, WIDE, KeyCode::Char('s'), KeyModifiers::NONE);
        click_label(&mut app, WIDE, "Inferno");
        click_label(&mut app, WIDE, "[OFF] Theme background");
        click_label(&mut app, WIDE, "Cancel");
        assert!(!app.show_device_modal);
        assert_eq!(app.theme().name(), "Viridis");
        assert!(app.transparent);
    }

    #[test]
    fn second_identically_named_input_selects_its_own_row() {
        let mut app = app();
        app.available_devices[1].name = app.stream_handle.device_name.clone();
        app.open_device_modal();
        assert_eq!(app.device_modal_selected, None);
        app.select_modal_device(1);
        assert!(std::ptr::eq(
            app.requested_input().unwrap(),
            &app.available_devices[1]
        ));
    }

    #[test]
    fn enter_keeps_active_stream_when_device_is_missing() {
        let mut app = app();
        app.available_devices.remove(0);
        app.open_device_modal();
        assert_eq!(app.device_modal_selected, None);
        key(&mut app, WIDE, KeyCode::Enter, KeyModifiers::NONE);
        assert!(!app.show_device_modal);
        assert_eq!(app.stream_handle.device_name, "Test input");
    }

    #[test]
    fn disconnect_after_selection_keeps_stream_on_enter() {
        let mut app = app();
        app.open_device_modal();
        app.select_modal_device(1);
        // The selected row is still visible, but its input cannot be opened.
        app.available_devices[1].device = None;
        key(&mut app, WIDE, KeyCode::Enter, KeyModifiers::NONE);
        assert!(app.show_device_modal);
        assert!(app
            .device_modal_error
            .unwrap()
            .contains("Disconnected input"));
        assert_eq!(app.stream_handle.device_name, "Test input");
    }

    #[test]
    fn failed_input_switch_keeps_stream_and_analysis_and_shows_error() {
        let mut app = app();
        app.waveform.append(&[0.4], &[0.2], 16);
        key(&mut app, WIDE, KeyCode::Char('s'), KeyModifiers::NONE);
        click_label(&mut app, WIDE, "Disconnected input");
        click_label(&mut app, WIDE, "[2] In 3-4");
        click_label(&mut app, WIDE, " Left ");
        click_label(&mut app, WIDE, "[OFF] Discrete");
        click_label(&mut app, WIDE, "Apply & Close");

        assert!(app.show_device_modal);
        assert_eq!(app.stream_handle.device_name, "Test input");
        assert_eq!(app.stream_handle.get_selected_pair(), 0);
        assert_eq!(
            app.stream_handle.get_channel_mode(),
            ChannelMode::StereoSplit
        );
        assert!(app.dsp.interpolate);
        assert_eq!(app.waveform.sample(0, 0), 0.4);
        let buffer = render(&app, WIDE);
        assert!((0..WIDE.height)
            .any(|y| row(&buffer, y).contains("Audio input 'Disconnected input' is unavailable")));
        click_label(&mut app, WIDE, "Cancel");
        assert!(!app.show_device_modal);
    }

    #[test]
    fn tabs_can_be_clicked_and_navigated_by_keyboard() {
        let mut app = app();
        click_label(&mut app, WIDE, "[7] Goniometer");
        assert_eq!(app.current_view, AppView::Goniometer);
        key(&mut app, NARROW, KeyCode::Tab, KeyModifiers::NONE);
        assert_eq!(app.current_view, AppView::Dashboard);
        click_label(&mut app, NARROW, "[2] Scope");
        assert_eq!(app.current_view, AppView::Oscilloscope);
        key(&mut app, NARROW, KeyCode::BackTab, KeyModifiers::SHIFT);
        assert_eq!(app.current_view, AppView::Dashboard);
    }

    #[test]
    fn footer_keeps_common_shortcuts_in_the_same_columns_and_varies_by_view() {
        let mut app = app();
        for area in [WIDE, NARROW] {
            let mut reference = None;
            for digit in '1'..='7' {
                key(&mut app, area, KeyCode::Char(digit), KeyModifiers::NONE);
                let footer = row(&render(&app, area), area.height - 1);
                let positions = ["[S]", "[Del]", "[Space]", "[+/-]", "[A]"]
                    .map(|key| footer.find(key).unwrap());
                assert_eq!(*reference.get_or_insert(positions), positions);
                if digit == '7' {
                    assert!(!footer.contains("[M]"));
                }
                if area == WIDE && matches!(digit, '5' | '6') {
                    assert!(footer.contains("[W]indow"));
                    assert!(footer.find("Block").unwrap() < footer.find("Overlap").unwrap());
                }
            }
        }
    }

    #[test]
    fn cursor_keys_move_rendered_line_and_update_frequency() {
        let mut app = app();
        key(&mut app, NARROW, KeyCode::Char('3'), KeyModifiers::NONE);
        let cursor = |app: &App| {
            let buffer = render(app, NARROW);
            (1..NARROW.width - 1)
                .find(|&x| buffer[(x, 5)].symbol() == "│")
                .unwrap()
        };
        key(&mut app, NARROW, KeyCode::Right, KeyModifiers::NONE);
        let start = cursor(&app);
        let frequency = app.cursor_frequency();
        key(&mut app, NARROW, KeyCode::Right, KeyModifiers::NONE);
        assert_eq!(cursor(&app), start + 1);
        assert!(app.cursor_frequency() > frequency);
        key(&mut app, NARROW, KeyCode::Left, KeyModifiers::SHIFT);
        assert_eq!(cursor(&app), start - 4);
        let buffer = render(&app, NARROW);
        let x = cursor(&app);
        assert_eq!(buffer[(x, 5)].bg, buffer[(x + 1, 5)].bg);
    }
}
