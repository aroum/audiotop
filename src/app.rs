use crate::audio::devices::{AudioDeviceInfo, AudioDeviceManager};
use crate::audio::stream::{create_input_stream, AudioStreamHandle, ChannelMode, StereoFrame};
use crate::config::{config_dir, AppConfig};
use crate::dsp::waveform::Waveform;
use crate::dsp::{DspProcessor, MAX_SPECTROGRAM_SECONDS};
use crate::ui::theme::Theme;
use crate::ui::views::oscilloscope::TriggerSlope;
use anyhow::Context;
use anyhow::Result;
use ratatui::style::Color;
use std::time::{Duration, Instant};

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum AppView {
    Dashboard,
    Oscilloscope,
    Spectrum,
    Octave,
    Waterfall,  // Spectrogram (2D)
    Isometric,  // Waterfall (3D)
    Goniometer, // Vectorscope / Goniometer
}

impl AppView {
    pub fn next(&self) -> Self {
        match self {
            AppView::Dashboard => AppView::Oscilloscope,
            AppView::Oscilloscope => AppView::Spectrum,
            AppView::Spectrum => AppView::Octave,
            AppView::Octave => AppView::Waterfall,
            AppView::Waterfall => AppView::Isometric,
            AppView::Isometric => AppView::Goniometer,
            AppView::Goniometer => AppView::Dashboard,
        }
    }

    pub fn prev(&self) -> Self {
        match self {
            AppView::Dashboard => AppView::Goniometer,
            AppView::Oscilloscope => AppView::Dashboard,
            AppView::Spectrum => AppView::Oscilloscope,
            AppView::Octave => AppView::Spectrum,
            AppView::Waterfall => AppView::Octave,
            AppView::Isometric => AppView::Waterfall,
            AppView::Goniometer => AppView::Isometric,
        }
    }
}

const MAX_WAVEFORM_SAMPLES: usize = 1_048_576;
pub const TRIGGER_LOOKBACK_SAMPLES: usize = 4096;

pub struct App {
    pub current_view: AppView,
    pub themes: Vec<Theme>,
    pub theme_index: usize,
    pub transparent: bool,
    pub color_lut: [Color; 256],
    pub is_paused: bool,
    pub should_quit: bool,
    pub show_axes: bool,
    pub cursor_enabled: bool,
    pub cursor_pos: f32,
    save_config_at: Option<Instant>,
    pub waterfall_duration_sec: usize,
    pub block_size: usize,

    // Oscilloscope Trigger
    pub trigger_slope: TriggerSlope,
    pub trigger_level: f32,

    // Audio stream & DSP
    device_manager: Option<AudioDeviceManager>,
    pub stream_handle: AudioStreamHandle,
    pub dsp: DspProcessor,

    // Buffers for visualization (L and R)
    pub waveform: Waveform,
    pub waveform_size: usize,

    // Persistent scratch buffers to eliminate per-frame heap churn
    audio_temp_buf: Vec<StereoFrame>,
    preferred_sample_rate: Option<u32>,
    raw_slice_l: Vec<f32>,
    raw_slice_r: Vec<f32>,
    slice_l: Vec<f32>,
    slice_r: Vec<f32>,

    // Device modal state
    pub show_device_modal: bool,
    pub device_modal_error: Option<String>,
    pub available_devices: Vec<AudioDeviceInfo>,
    pub device_modal_selected: Option<usize>,
    pub active_device_row: Option<usize>,
    pub pair_modal_selected: usize,
    pub mode_modal_selected: ChannelMode,
    modal_initial_theme: usize,
    modal_initial_transparent: bool,
    pub modal_interpolate: bool,

    // Frame rate stats
    pub fps: f64,
    pub last_frame_time: Instant,
    pub frame_count: u32,
    pub fps_calc_time: Instant,
}

impl App {
    pub fn new(
        device_manager: Option<AudioDeviceManager>,
        stream_handle: AudioStreamHandle,
        fft_size: usize,
        preferred_sample_rate: Option<u32>,
        config: AppConfig,
    ) -> Self {
        let available_devices = device_manager
            .as_ref()
            .and_then(|manager| manager.list_input_devices().ok())
            .unwrap_or_default();
        let mut dsp = DspProcessor::new(fft_size, 4096);
        dsp.overlap_percent = config.overlap_percent.min(crate::dsp::MAX_OVERLAP_PERCENT);
        dsp.freq_scale = config.freq_scale;
        dsp.set_window(config.window_type);
        dsp.gain_db = config.gain_db;
        dsp.interpolate = config.interpolate;
        dsp.octave_analyzer.set_fraction(config.octave_fraction);

        let waveform_size = config.waveform_size.clamp(48, MAX_WAVEFORM_SAMPLES);
        let current_pair = stream_handle.get_selected_pair();
        let current_mode = stream_handle.get_channel_mode();
        let theme_dir = device_manager
            .as_ref()
            .and_then(|_| config_dir())
            .map(|dir| dir.join("themes"));
        let themes = Theme::load_all(theme_dir.as_deref());
        let theme_index = themes
            .iter()
            .position(|theme| theme.selection() == config.theme)
            .unwrap_or(0);
        let color_lut = themes[theme_index].build_lut();

        Self {
            current_view: AppView::Dashboard,
            themes,
            theme_index,
            transparent: config.transparent,
            color_lut,
            is_paused: false,
            should_quit: false,
            show_axes: config.show_axes,
            cursor_enabled: config.cursor_enabled,
            cursor_pos: config.cursor_pos.clamp(0.0, 1.0),
            save_config_at: None,
            waterfall_duration_sec: config
                .waterfall_duration_sec
                .clamp(1, MAX_SPECTROGRAM_SECONDS),
            block_size: config.block_size.clamp(256, 8192),

            trigger_slope: config.trigger_slope,
            trigger_level: config.trigger_level,

            device_manager,
            stream_handle,
            dsp,

            waveform: Waveform::default(),
            waveform_size,

            audio_temp_buf: vec![[0.0; 2]; 32768],
            preferred_sample_rate,
            raw_slice_l: Vec::with_capacity(4096),
            raw_slice_r: Vec::with_capacity(4096),
            slice_l: Vec::with_capacity(4096),
            slice_r: Vec::with_capacity(4096),

            show_device_modal: false,
            device_modal_error: None,
            available_devices,
            device_modal_selected: None,
            active_device_row: None,
            pair_modal_selected: current_pair,
            mode_modal_selected: current_mode,
            modal_initial_theme: theme_index,
            modal_initial_transparent: config.transparent,
            modal_interpolate: config.interpolate,

            fps: 60.0,
            last_frame_time: Instant::now(),
            frame_count: 0,
            fps_calc_time: Instant::now(),
        }
    }

    pub fn theme(&self) -> &Theme {
        &self.themes[self.theme_index]
    }

    pub fn set_theme(&mut self, index: usize) {
        self.theme_index = index;
        self.color_lut = self.theme().build_lut();
    }

    pub fn cycle_theme(&mut self, backwards: bool) {
        let step = if backwards { self.themes.len() - 1 } else { 1 };
        self.set_theme((self.theme_index + step) % self.themes.len());
    }

    #[inline]
    pub fn color_at(&self, t: f32) -> Color {
        let idx = (t.clamp(0.0, 1.0) * 255.0).round() as usize;
        self.color_lut[idx]
    }

    pub fn save_config(&mut self) {
        self.save_config_at = None;
        #[cfg(test)]
        if self.device_manager.is_none() {
            return;
        }
        let config = AppConfig {
            theme: self.theme().selection(),
            transparent: self.transparent,
            freq_scale: self.dsp.freq_scale,
            window_type: self.dsp.window_type,
            gain_db: self.dsp.gain_db,
            show_axes: self.show_axes,
            pair_idx: self.stream_handle.get_selected_pair(),
            channel_mode: self.stream_handle.get_channel_mode(),
            last_device_name: Some(self.stream_handle.device_name.clone()),
            cursor_enabled: self.cursor_enabled,
            cursor_pos: self.cursor_pos,
            waveform_size: self.waveform_size,
            waterfall_duration_sec: self.waterfall_duration_sec,
            block_size: self.block_size,
            overlap_percent: self.dsp.overlap_percent,
            octave_fraction: self.dsp.octave_analyzer.fraction,
            trigger_slope: self.trigger_slope,
            trigger_level: self.trigger_level,
            interpolate: self.dsp.interpolate,
        };
        config.save();
    }

    pub fn increase_history_or_zoom(&mut self) {
        let sr = if self.stream_handle.sample_rate > 0 {
            self.stream_handle.sample_rate as f32
        } else {
            48000.0
        };
        match self.current_view {
            AppView::Oscilloscope => {
                let steps_ms: [f32; 13] = [
                    1.0, 2.0, 5.0, 10.0, 25.0, 50.0, 100.0, 250.0, 500.0, 1000.0, 2000.0, 5000.0,
                    10000.0,
                ];
                let current_ms = (self.waveform_size as f32 / sr) * 1000.0;
                if let Some(&next_ms) = steps_ms.iter().find(|&&ms| ms > current_ms + 0.5) {
                    let new_samples = ((next_ms / 1000.0) * sr).round() as usize;
                    self.waveform_size = new_samples.clamp(48, MAX_WAVEFORM_SAMPLES);
                    self.defer_config_save();
                }
            }
            AppView::Waterfall | AppView::Isometric | AppView::Dashboard => {
                let steps_sec: [usize; 6] = [1, 2, 3, 5, 10, 30];
                if let Some(&next_sec) =
                    steps_sec.iter().find(|&&s| s > self.waterfall_duration_sec)
                {
                    self.waterfall_duration_sec = next_sec;
                    self.save_config();
                }
            }
            _ => {}
        }
    }

    pub fn decrease_history_or_zoom(&mut self) {
        let sr = if self.stream_handle.sample_rate > 0 {
            self.stream_handle.sample_rate as f32
        } else {
            48000.0
        };
        match self.current_view {
            AppView::Oscilloscope => {
                let steps_ms: [f32; 13] = [
                    1.0, 2.0, 5.0, 10.0, 25.0, 50.0, 100.0, 250.0, 500.0, 1000.0, 2000.0, 5000.0,
                    10000.0,
                ];
                let current_ms = (self.waveform_size as f32 / sr) * 1000.0;
                if let Some(&prev_ms) = steps_ms.iter().rev().find(|&&ms| ms < current_ms - 0.5) {
                    let new_samples = ((prev_ms / 1000.0) * sr).round() as usize;
                    self.waveform_size = new_samples.clamp(48, MAX_WAVEFORM_SAMPLES);
                    self.defer_config_save();
                }
            }
            AppView::Waterfall | AppView::Isometric | AppView::Dashboard => {
                let steps_sec: [usize; 6] = [1, 2, 3, 5, 10, 30];
                if let Some(&prev_sec) = steps_sec
                    .iter()
                    .rev()
                    .find(|&&s| s < self.waterfall_duration_sec)
                {
                    self.waterfall_duration_sec = prev_sec;
                    self.save_config();
                }
            }
            _ => {}
        }
    }

    pub fn adjust_overlap(&mut self, increase: bool) {
        if self.dsp.step_overlap(increase) {
            self.defer_config_save();
        }
    }

    pub fn increase_block_size(&mut self) {
        let sizes = [256, 512, 1024, 2048, 4096, 8192];
        if let Some(&next) = sizes.iter().find(|&&sz| sz > self.block_size) {
            self.block_size = next;
            self.save_config();
        }
    }

    pub fn decrease_block_size(&mut self) {
        let sizes = [256, 512, 1024, 2048, 4096, 8192];
        if let Some(&prev) = sizes.iter().rev().find(|&&sz| sz < self.block_size) {
            self.block_size = prev;
            self.save_config();
        }
    }

    pub fn cycle_trigger_slope(&mut self) {
        self.trigger_slope = self.trigger_slope.next();
        self.save_config();
    }

    pub fn cycle_octave_fraction(&mut self) {
        self.dsp.octave_analyzer.cycle_fraction();
        self.save_config();
    }

    pub fn toggle_cursor(&mut self) {
        self.cursor_enabled = !self.cursor_enabled;
        self.save_config();
    }

    pub fn move_cursor(&mut self, step: isize, area: ratatui::layout::Rect) {
        if !matches!(
            self.current_view,
            AppView::Dashboard
                | AppView::Spectrum
                | AppView::Octave
                | AppView::Waterfall
                | AppView::Isometric
        ) {
            return;
        }

        let columns = crate::ui::cursor_columns(self, area);
        if columns < 2 {
            return;
        }
        self.cursor_enabled = true;
        if self.current_view == AppView::Octave {
            let frequency = self.cursor_frequency();
            let bands = &self.dsp.octave_analyzer.bands;
            let current = bands
                .partition_point(|&(_, _, high)| high < frequency)
                .min(bands.len() - 1);
            let mut next = current;
            for _ in 0..step.unsigned_abs() {
                let mut candidate = next;
                loop {
                    let adjacent = candidate
                        .saturating_add_signed(step.signum())
                        .min(bands.len() - 1);
                    if adjacent == candidate {
                        break;
                    }
                    candidate = adjacent;
                    if crate::ui::octave_cursor_column(candidate, bands.len(), columns)
                        != crate::ui::octave_cursor_column(next, bands.len(), columns)
                    {
                        next = candidate;
                        break;
                    }
                }
            }
            if next != current || !(bands[current].1..=bands[current].2).contains(&frequency) {
                self.cursor_pos = self.dsp.freq_scale.freq_to_t(
                    bands[next].0,
                    self.dsp.min_freq,
                    self.dsp.max_freq,
                );
            }
        } else {
            self.cursor_pos = crate::ui::step_cursor(self.cursor_pos, columns, step);
        }
        self.defer_config_save();
    }

    pub fn cursor_frequency(&self) -> f32 {
        self.dsp
            .freq_scale
            .map_to_freq(self.cursor_pos, self.dsp.min_freq, self.dsp.max_freq)
    }

    pub fn cycle_frequency_scale(&mut self) {
        let frequency = self.cursor_frequency();
        self.dsp.cycle_scale();
        self.cursor_pos =
            self.dsp
                .freq_scale
                .freq_to_t(frequency, self.dsp.min_freq, self.dsp.max_freq);
        self.save_config();
    }

    pub fn toggle_axes(&mut self) {
        self.show_axes = !self.show_axes;
        self.save_config();
    }

    pub fn channel_mode_label(&self, view: AppView) -> &'static str {
        if !self.stream_handle.selected_pair_has_right() {
            return ChannelMode::LeftOnly.name();
        }
        let mode = if view == AppView::Goniometer {
            ChannelMode::StereoSplit
        } else {
            self.stream_handle.get_channel_mode()
        };
        mode.name()
    }

    pub fn cycle_channel_mode(&mut self) {
        if self.current_view == AppView::Goniometer {
            return;
        }
        let next_mode = self.stream_handle.get_channel_mode().next();
        self.set_channel_mode(next_mode);
        self.mode_modal_selected = next_mode;
        self.save_config();
    }

    pub(crate) fn requested_input(&self) -> Option<&AudioDeviceInfo> {
        self.device_modal_selected
            .filter(|row| Some(*row) != self.active_device_row)
            .and_then(|row| self.available_devices.get(row))
    }

    fn switch_device(&mut self) -> Result<()> {
        let pair = self.pair_modal_selected;
        let mode = self.mode_modal_selected;
        let selected = self.requested_input();
        if selected.is_none() && pair == self.stream_handle.get_selected_pair() {
            self.set_channel_mode(mode);
            return Ok(());
        }
        let (device, name) = match selected {
            Some(info) => (info.device.as_ref(), &info.name),
            None => (
                self.stream_handle.device.as_ref(),
                &self.stream_handle.device_name,
            ),
        };
        let device = device.with_context(|| format!("Audio input '{name}' is unavailable"))?;
        let stream_handle =
            create_input_stream(device, name.clone(), self.preferred_sample_rate, pair, mode)?;
        self.stream_handle = stream_handle;
        self.reset_analysis();
        Ok(())
    }

    fn set_channel_mode(&mut self, mode: ChannelMode) {
        if self.stream_handle.get_channel_mode() != mode {
            self.stream_handle.set_channel_mode(mode);
            self.reset_analysis();
        }
    }

    pub fn clear_graph_history(&mut self) {
        self.stream_handle.discard_pending_frames();
        self.reset_analysis();
    }

    fn reset_analysis(&mut self) {
        self.dsp.reset_stream();
        self.waveform.clear();
    }

    pub fn modal_pair_count(&self) -> usize {
        let channels = self
            .device_modal_selected
            .and_then(|row| self.available_devices.get(row))
            .map_or(self.stream_handle.total_channels, |device| device.channels);
        usize::from(channels).div_ceil(2).max(1)
    }

    pub fn select_modal_device(&mut self, index: usize) {
        if index < self.available_devices.len() {
            self.device_modal_selected = Some(index);
            self.pair_modal_selected = self.pair_modal_selected.min(self.modal_pair_count() - 1);
            self.device_modal_error = None;
        }
    }

    pub fn adjust_gain(&mut self, delta: f32) {
        let gain = (self.dsp.gain_db + delta).clamp(-40.0, 40.0).round();
        if gain != self.dsp.gain_db {
            self.dsp.gain_db = gain;
            self.defer_config_save();
        }
    }

    pub fn adjust_trigger(&mut self, delta: f32) {
        let level = (self.trigger_level + delta).clamp(-1.0, 1.0);
        if level != self.trigger_level {
            self.trigger_level = level;
            self.defer_config_save();
        }
    }

    fn defer_config_save(&mut self) {
        self.save_config_at = Some(Instant::now() + Duration::from_millis(250));
    }

    pub fn save_config_if_due(&mut self) {
        if !self.show_device_modal && self.save_config_at.is_some_and(|at| Instant::now() >= at) {
            self.save_config();
        }
    }

    pub fn refresh_devices(&mut self) {
        if let Some(manager) = &self.device_manager {
            self.available_devices = manager.list_input_devices().unwrap_or_default();
        }
        let mut matches = self
            .available_devices
            .iter()
            .enumerate()
            .filter(|(_, dev)| dev.name == self.stream_handle.device_name);
        let first = matches.next().map(|(row, _)| row);
        self.active_device_row = first.filter(|_| matches.next().is_none());
        self.device_modal_selected = self.active_device_row;
    }

    pub fn open_device_modal(&mut self) {
        self.refresh_devices();
        self.pair_modal_selected = self.stream_handle.get_selected_pair();
        self.mode_modal_selected = self.stream_handle.get_channel_mode();
        self.pair_modal_selected = self.pair_modal_selected.min(self.modal_pair_count() - 1);
        self.device_modal_error = None;
        self.modal_initial_theme = self.theme_index;
        self.modal_initial_transparent = self.transparent;
        self.modal_interpolate = self.dsp.interpolate;
        self.show_device_modal = true;
    }

    pub fn cancel_device_modal(&mut self) {
        self.set_theme(self.modal_initial_theme);
        self.transparent = self.modal_initial_transparent;
        self.pair_modal_selected = self.stream_handle.get_selected_pair();
        self.mode_modal_selected = self.stream_handle.get_channel_mode();
        self.show_device_modal = false;
    }

    pub fn apply_device_modal(&mut self) {
        match self.switch_device() {
            Ok(()) => {
                self.dsp.interpolate = self.modal_interpolate;
                self.save_config();
                self.show_device_modal = false;
            }
            Err(err) => self.device_modal_error = Some(format!("{err:#}")),
        }
    }

    pub fn update(&mut self) {
        let now = Instant::now();
        let dt = now
            .duration_since(self.last_frame_time)
            .as_secs_f32()
            .min(0.1);
        self.last_frame_time = now;

        self.frame_count += 1;
        let elapsed_fps = now.duration_since(self.fps_calc_time).as_secs_f64();
        if elapsed_fps >= 0.5 {
            self.fps = self.frame_count as f64 / elapsed_fps;
            self.frame_count = 0;
            self.fps_calc_time = now;
        }

        let n_frames = self
            .stream_handle
            .read_stereo_frames(&mut self.audio_temp_buf);

        if n_frames > 0 && !self.is_paused {
            self.raw_slice_l.clear();
            self.raw_slice_r.clear();
            self.slice_l.clear();
            self.slice_r.clear();

            if self.raw_slice_l.capacity() < n_frames {
                self.raw_slice_l.reserve(n_frames);
                self.raw_slice_r.reserve(n_frames);
                self.slice_l.reserve(n_frames);
                self.slice_r.reserve(n_frames);
            }

            let mode = self.stream_handle.get_channel_mode();
            for &[raw_l, raw_r] in &self.audio_temp_buf[..n_frames] {
                self.raw_slice_l.push(raw_l);
                self.raw_slice_r.push(raw_r);

                match mode {
                    ChannelMode::StereoSplit => {
                        self.slice_l.push(raw_l);
                        self.slice_r.push(raw_r);
                    }
                    ChannelMode::LeftOnly => {
                        self.slice_l.push(raw_l);
                        self.slice_r.push(raw_l);
                    }
                    ChannelMode::RightOnly => {
                        self.slice_l.push(raw_r);
                        self.slice_r.push(raw_r);
                    }
                    ChannelMode::MonoMix => {
                        let mono = (raw_l + raw_r) * 0.5;
                        self.slice_l.push(mono);
                        self.slice_r.push(mono);
                    }
                }
            }

            // Keep enough history for the widest scope view and the trigger search.
            let capacity = (self.stream_handle.sample_rate as usize * 10)
                .max(self.waveform_size)
                .min(MAX_WAVEFORM_SAMPLES)
                + TRIGGER_LOOKBACK_SAMPLES;
            self.waveform.append(&self.slice_l, &self.slice_r, capacity);

            // Lazy computation: only do expensive spectrum operations if visible
            let need_spectrum = matches!(
                self.current_view,
                AppView::Spectrum | AppView::Octave | AppView::Dashboard
            ) || (self.current_view == AppView::Waterfall
                && !self.cursor_enabled);
            let need_goniometer =
                matches!(self.current_view, AppView::Goniometer | AppView::Dashboard);
            let need_octave = matches!(self.current_view, AppView::Octave | AppView::Dashboard);

            let target_visual_bins = 256;
            // Balance the blocks so a tiny tail does not dominate the meter readout.
            let blocks = n_frames.div_ceil(self.block_size);
            let block_len = n_frames.div_ceil(blocks);
            for start in (0..n_frames).step_by(block_len) {
                let end = (start + block_len).min(n_frames);
                self.dsp.process_incoming_stereo(
                    &self.slice_l[start..end],
                    &self.slice_r[start..end],
                    &self.raw_slice_l[start..end],
                    &self.raw_slice_r[start..end],
                    self.stream_handle.sample_rate,
                    target_visual_bins,
                    false,
                    need_goniometer,
                    false,
                    dt * (end - start) as f32 / n_frames as f32,
                );
            }
            if need_spectrum || need_octave {
                self.dsp.update_live_spectrum(
                    self.stream_handle.sample_rate,
                    target_visual_bins,
                    need_octave,
                    dt,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_app_view_cycle() {
        let v0 = AppView::Dashboard;
        let v1 = v0.next();
        assert_eq!(v1, AppView::Oscilloscope);
        let back_to_v0 = v1.prev();
        assert_eq!(back_to_v0, v0);

        // Test wrap-around backwards
        let last = v0.prev();
        assert_eq!(last, AppView::Goniometer);
        assert_eq!(last.next(), AppView::Dashboard);
    }
}
