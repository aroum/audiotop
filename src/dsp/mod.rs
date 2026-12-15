pub mod fft;
pub mod octave;
pub mod scales;
pub mod smoothing;
pub mod waveform;

use crate::dsp::fft::FftWindow;
use crate::dsp::octave::{OctaveAnalyzer, OctaveFraction};
use crate::dsp::scales::{BinMappingTable, FrequencyScale};
use crate::dsp::smoothing::{SpectrumSmoother, PEAK_RELEASE_SECONDS};
use rustfft::num_complex::Complex;
use rustfft::{Fft, FftPlanner};
use std::sync::Arc;

use std::collections::VecDeque;

const FFT_SIZES: [usize; 7] = [256, 512, 1024, 2048, 4096, 8192, 16384];
const OVERLAP_STEPS: [usize; 6] = [0, 25, 50, 75, 90, 95];
pub const MAX_OVERLAP_PERCENT: usize = OVERLAP_STEPS[OVERLAP_STEPS.len() - 1];
pub const SPECTROGRAM_ROWS_PER_SECOND: usize = 25;
pub const MAX_SPECTROGRAM_SECONDS: usize = 30;
const SPECTROGRAM_BINS: usize = 256;
const SPECTROGRAM_FLOOR_DB: f32 = -140.0;
const MIN_ROLLING_BUFFER_SIZE: usize = 65536;
const ROLLING_BUFFER_MARGIN: usize = 32768;
type SpectrumRow = (Vec<f32>, Vec<f32>);

const METER_SILENCE_DB: f32 = -120.0;

fn meter_peak(previous: f32, amplitude: f32, release: f32) -> f32 {
    let measured = (20.0 * amplitude.max(1e-6).log10()).max(METER_SILENCE_DB);
    let falling = METER_SILENCE_DB + (previous - METER_SILENCE_DB) * release;
    measured.max(falling)
}

fn signal_window(samples: &[f32], was_open: bool) -> (f32, bool) {
    // Open near -66 dBFS RMS and close near -72 dBFS for stable idle behavior.
    let threshold = if was_open { 0.00025_f32 } else { 0.0005_f32 };
    let mean = samples.iter().sum::<f32>() / samples.len() as f32;
    let power = samples
        .iter()
        .map(|sample| (sample - mean).powi(2))
        .sum::<f32>()
        / samples.len() as f32;
    (mean, power >= threshold * threshold)
}

pub struct DspProcessor {
    pub fft_size: usize,
    pub overlap_percent: usize,
    pub window_type: FftWindow,
    pub freq_scale: FrequencyScale,
    pub min_db: f32,
    pub max_db: f32,
    pub min_freq: f32,
    pub max_freq: f32,
    pub gain_db: f32,
    pub interpolate: bool,

    fft: Arc<dyn Fft<f32>>,
    window: Vec<f32>,
    fft_buffer: Vec<Complex<f32>>,
    fft_scratch: Vec<Complex<f32>>,
    raw_mags: Vec<f32>,
    raw_mags_r: Vec<f32>,
    pub smoother: SpectrumSmoother,
    pub smoother_r: SpectrumSmoother,
    pub octave_analyzer: OctaveAnalyzer,
    pub bin_mapping_table: Option<BinMappingTable>,
    pub visual_spectrum_l: Vec<f32>,
    pub visual_spectrum_r: Vec<f32>,
    rolling_sample_buffer: Vec<f32>,
    rolling_sample_buffer_r: Vec<f32>,
    spectrogram: VecDeque<SpectrumRow>,
    spectrogram_rows_written: u64,
    samples_since_spectrum: usize,

    // Stereo & Audio level metrics
    pub current_rms_db_l: f32,
    pub current_rms_db_r: f32,
    pub current_peak_db_l: f32,
    pub current_peak_db_r: f32,
    pub dominant_freq: Option<f32>,
    spectrum_signal: [bool; 2],
    spectrum_peak_visible: [bool; 2],
    pub phase_correlation: f32,
    pub stereo_balance: f32,
    pub goniometer_points: VecDeque<(f32, f32)>,
}

impl DspProcessor {
    pub fn new(fft_size: usize, _max_history: usize) -> Self {
        let mut planner = FftPlanner::new();
        let fft = planner.plan_fft_forward(fft_size);
        let scratch_len = fft.get_inplace_scratch_len();
        let window_type = FftWindow::BlackmanHarris;
        let window = window_type.generate_window(fft_size);

        let rolling_len =
            MIN_ROLLING_BUFFER_SIZE.max(fft_size.saturating_add(ROLLING_BUFFER_MARGIN));
        Self {
            fft_size,
            overlap_percent: 0,
            window_type,
            freq_scale: FrequencyScale::Logarithmic,
            min_db: -80.0,
            max_db: 0.0,
            min_freq: 20.0,
            max_freq: 20000.0,
            gain_db: 0.0,
            interpolate: true,

            fft,
            window,
            fft_buffer: vec![Complex::new(0.0, 0.0); fft_size],
            fft_scratch: vec![Complex::new(0.0, 0.0); scratch_len],
            raw_mags: vec![0.0; fft_size / 2],
            raw_mags_r: vec![0.0; fft_size / 2],
            smoother: SpectrumSmoother::new(128),
            smoother_r: SpectrumSmoother::new(128),
            octave_analyzer: OctaveAnalyzer::new(OctaveFraction::Third),
            bin_mapping_table: None,
            visual_spectrum_l: vec![0.0; 256],
            visual_spectrum_r: vec![0.0; 256],
            rolling_sample_buffer: vec![0.0; rolling_len],
            rolling_sample_buffer_r: vec![0.0; rolling_len],

            spectrogram: VecDeque::new(),
            spectrogram_rows_written: 0,
            samples_since_spectrum: 0,

            current_rms_db_l: -100.0,
            current_rms_db_r: -100.0,
            current_peak_db_l: METER_SILENCE_DB,
            current_peak_db_r: METER_SILENCE_DB,
            dominant_freq: None,
            spectrum_signal: [false; 2],
            spectrum_peak_visible: [false; 2],
            phase_correlation: 1.0,
            stereo_balance: 0.0,
            goniometer_points: VecDeque::with_capacity(2048),
        }
    }

    pub fn set_fft_size(&mut self, new_size: usize) {
        if new_size == self.fft_size || new_size == 0 {
            return;
        }
        let rolling_len = self.rolling_sample_buffer.len();
        let needed = new_size.saturating_add(ROLLING_BUFFER_MARGIN);
        if needed > rolling_len {
            for buffer in [
                &mut self.rolling_sample_buffer,
                &mut self.rolling_sample_buffer_r,
            ] {
                buffer.resize(needed, 0.0);
                buffer.rotate_right(needed - rolling_len);
            }
        }
        self.fft_size = new_size;
        let mut planner = FftPlanner::new();
        self.fft = planner.plan_fft_forward(new_size);
        self.window = self.window_type.generate_window(new_size);
        self.fft_buffer = vec![Complex::new(0.0, 0.0); new_size];
        self.fft_scratch
            .resize(self.fft.get_inplace_scratch_len(), Complex::new(0.0, 0.0));
        self.raw_mags = vec![0.0; new_size / 2];
        self.raw_mags_r = vec![0.0; new_size / 2];
        self.bin_mapping_table = None;
    }

    pub fn next_fft_size(&mut self) {
        if let Some(size) = FFT_SIZES.into_iter().find(|&size| size > self.fft_size) {
            self.set_fft_size(size);
        }
    }

    pub fn prev_fft_size(&mut self) {
        if let Some(size) = FFT_SIZES
            .into_iter()
            .rev()
            .find(|&size| size < self.fft_size)
        {
            self.set_fft_size(size);
        }
    }

    pub fn step_overlap(&mut self, increase: bool) -> bool {
        let previous = self.overlap_percent;
        let next = if increase {
            OVERLAP_STEPS.into_iter().find(|&value| value > previous)
        } else {
            OVERLAP_STEPS
                .into_iter()
                .rev()
                .find(|&value| value < previous)
        };
        if let Some(next) = next {
            self.overlap_percent = next;
        }
        self.overlap_percent != previous
    }

    pub fn cycle_window(&mut self) {
        self.set_window(self.window_type.next());
    }

    pub fn set_window(&mut self, window: FftWindow) {
        self.window_type = window;
        self.window = window.generate_window(self.fft_size);
    }

    pub fn cycle_scale(&mut self) {
        self.freq_scale = self.freq_scale.next();
        self.bin_mapping_table = None;
        self.clear_spectrogram();
    }

    pub fn ensure_bin_mapping(&mut self, sample_rate: u32, target_bins: usize) {
        let num_fft_bins = self.fft_size / 2;
        let need_rebuild = match &self.bin_mapping_table {
            Some(table) => !table.matches(
                self.freq_scale,
                num_fft_bins,
                sample_rate,
                target_bins,
                self.min_freq,
                self.max_freq,
                self.interpolate,
            ),
            None => true,
        };

        if need_rebuild {
            self.bin_mapping_table = Some(BinMappingTable::new(
                self.freq_scale,
                num_fft_bins,
                sample_rate,
                target_bins,
                self.min_freq,
                self.max_freq,
                self.interpolate,
            ));
        }

        if self.visual_spectrum_l.len() != target_bins {
            self.visual_spectrum_l.resize(target_bins, 0.0);
            self.visual_spectrum_r.resize(target_bins, 0.0);
        }
    }

    pub fn spectrum_has_peak(&self, channel: usize) -> bool {
        self.spectrum_peak_visible[channel]
    }

    fn compute_fft_internal(
        &mut self,
        offset: usize,
        sample_rate: u32,
        dc: [f32; 2],
        active: [bool; 2],
        level: impl Fn(f32) -> f32,
    ) -> [(f32, f32); 2] {
        let hz_per_bin = sample_rate as f32 / self.fft_size as f32;
        let first = ((self.min_freq / hz_per_bin).ceil() as usize).max(1);
        let last = (self.max_freq / hz_per_bin).floor() as usize;
        let norm_factor = 2.0 / self.fft_size as f32;
        let mut peaks = [(0.0, 0.0); 2];

        let channels = [
            (
                &self.rolling_sample_buffer,
                &mut self.raw_mags,
                &mut self.visual_spectrum_l,
            ),
            (
                &self.rolling_sample_buffer_r,
                &mut self.raw_mags_r,
                &mut self.visual_spectrum_r,
            ),
        ];
        let band_bins = (last.saturating_add(1).min(self.fft_size / 2)).saturating_sub(first);
        let prominence = (band_bins as f32 * 0.30).clamp(1.0, 16.0);
        for (channel, (samples, magnitudes, spectrum)) in channels.into_iter().enumerate() {
            if !active[channel] {
                magnitudes.fill(0.0);
                spectrum.fill(0.0);
                continue;
            }

            for (i, &sample) in samples[offset..][..self.fft_size].iter().enumerate() {
                let windowed = (sample - dc[channel]) * self.window[i];
                self.fft_buffer[i] = Complex::new(windowed, 0.0);
            }
            self.fft
                .process_with_scratch(&mut self.fft_buffer, &mut self.fft_scratch);

            let mut band_power = 0.0;
            for (i, magnitude) in magnitudes.iter_mut().enumerate() {
                let mag = self.fft_buffer[i].norm() * norm_factor;
                if i >= first && i <= last {
                    band_power += mag * mag;
                    if mag > peaks[channel].1 {
                        peaks[channel] = (i as f32 * hz_per_bin, mag);
                    }
                }
                *magnitude = level(20.0 * mag.max(1e-7).log10());
            }

            // Broadband noise can be audible without having a meaningful peak.
            let (_, strongest) = peaks[channel];
            if strongest * strongest * (band_bins as f32) < prominence * band_power {
                peaks[channel] = (0.0, 0.0);
            }

            if let Some(table) = &self.bin_mapping_table {
                table.resample_into(magnitudes, spectrum);
            }
        }

        peaks
    }

    pub fn reset_stream(&mut self) {
        self.rolling_sample_buffer.fill(0.0);
        self.rolling_sample_buffer_r.fill(0.0);
        self.clear_spectrogram();
        self.raw_mags.fill(0.0);
        self.raw_mags_r.fill(0.0);
        self.visual_spectrum_l.fill(0.0);
        self.visual_spectrum_r.fill(0.0);
        self.smoother = SpectrumSmoother::new(128);
        self.smoother_r = SpectrumSmoother::new(128);
        self.octave_analyzer = OctaveAnalyzer::new(self.octave_analyzer.fraction);
        self.current_rms_db_l = -100.0;
        self.current_rms_db_r = -100.0;
        self.current_peak_db_l = METER_SILENCE_DB;
        self.current_peak_db_r = METER_SILENCE_DB;
        self.dominant_freq = None;
        self.spectrum_signal = [false; 2];
        self.spectrum_peak_visible = [false; 2];
        self.phase_correlation = 1.0;
        self.stereo_balance = 0.0;
        self.goniometer_points.clear();
    }

    fn clear_spectrogram(&mut self) {
        self.spectrogram.clear();
        self.spectrogram_rows_written = 0;
        self.samples_since_spectrum = 0;
    }

    pub fn spectrogram_row(
        &self,
        position: usize,
        rows: usize,
        duration_seconds: usize,
        right: bool,
    ) -> [f32; SPECTROGRAM_BINS] {
        let span = (duration_seconds * SPECTROGRAM_ROWS_PER_SECOND) as u64;
        let total = self.spectrogram_rows_written;
        let mut peaks = [0.0_f32; SPECTROGRAM_BINS];
        if total == 0 || span == 0 || position >= rows {
            return peaks;
        }

        let rows_ago = (rows - 1 - position) as u64;
        let rows = rows as u64;
        let (start, end) = if span < rows {
            // At high display resolutions several pixels can share one FFT row.
            let offset = rows_ago * span / rows;
            let end = total.saturating_sub(offset);
            (end.saturating_sub(1), end)
        } else {
            // Anchor buckets to the audio timeline. A completed bucket keeps the
            // same FFT rows as new audio arrives, until it moves up a whole pixel.
            let newest_bucket = (total * rows - 1) / span;
            let Some(bucket) = newest_bucket.checked_sub(rows_ago) else {
                return peaks;
            };
            (
                bucket * span / rows,
                ((bucket + 1) * span / rows).min(total),
            )
        };

        let oldest = total - self.spectrogram.len() as u64;
        let start = start.saturating_sub(oldest) as usize;
        let end = end.saturating_sub(oldest) as usize;
        for (left, right_channel) in self.spectrogram.range(start..end) {
            let channel = if right { right_channel } else { left };
            for (peak, &level) in peaks.iter_mut().zip(channel) {
                *peak = peak.max(level);
            }
        }
        peaks
    }

    pub fn spectrogram_scroll_phase(
        &self,
        rows: usize,
        duration_seconds: usize,
        sample_rate: u32,
    ) -> f32 {
        let span = (duration_seconds * SPECTROGRAM_ROWS_PER_SECOND) as u64;
        let total = self.spectrogram_rows_written;
        if total == 0 || rows == 0 || rows as u64 > span {
            return 0.0;
        }
        let rows = rows as u64;
        let newest_bucket = (total * rows - 1) / span;
        let start = newest_bucket * span / rows;
        let end = (newest_bucket + 1) * span / rows;
        let hop = (sample_rate as usize / SPECTROGRAM_ROWS_PER_SECOND).max(1);
        let fraction = self.samples_since_spectrum as f32 / hop as f32;
        ((total - 1 - start) as f32 + fraction) / (end - start) as f32
    }

    #[inline]
    pub fn spectrogram_level(&self, stored: f32) -> f32 {
        if stored <= 0.0 {
            return 0.0;
        }
        let db = stored + SPECTROGRAM_FLOOR_DB + self.gain_db;
        ((db - self.min_db) / (self.max_db - self.min_db)).clamp(0.0, 1.0)
    }

    fn overlap_hop(&self) -> usize {
        (self
            .fft_size
            .saturating_mul(100 - self.overlap_percent.min(MAX_OVERLAP_PERCENT))
            / 100)
            .max(1)
    }

    fn update_spectrogram(&mut self, sample_count: usize, sample_rate: u32) {
        let hop = (sample_rate as usize / SPECTROGRAM_ROWS_PER_SECOND).max(1);
        let elapsed = self.samples_since_spectrum + sample_count;
        self.samples_since_spectrum = elapsed % hop;
        let latest_offset = self.rolling_sample_buffer.len() - self.fft_size;
        if elapsed < hop || self.samples_since_spectrum > latest_offset {
            return;
        }

        let available = (latest_offset - self.samples_since_spectrum) / hop + 1;
        let capacity = MAX_SPECTROGRAM_SECONDS * SPECTROGRAM_ROWS_PER_SECOND;
        let count = (elapsed / hop).min(available).min(capacity);
        self.ensure_bin_mapping(sample_rate, SPECTROGRAM_BINS);
        self.spectrogram_rows_written += count as u64;
        for row in (0..count).rev() {
            let offset = latest_offset - self.samples_since_spectrum - row * hop;
            // The mapping table aggregates nonnegative values. Store dB above the
            // measurement floor so display gain can be applied to old rows too.
            self.compute_fft_internal(offset, sample_rate, [0.0; 2], [true; 2], |db| {
                (db - SPECTROGRAM_FLOOR_DB).max(0.0)
            });
            let mut spectrum = if self.spectrogram.len() == capacity {
                self.spectrogram
                    .pop_front()
                    .expect("full spectrogram history")
            } else {
                (vec![0.0; SPECTROGRAM_BINS], vec![0.0; SPECTROGRAM_BINS])
            };
            spectrum.0.copy_from_slice(&self.visual_spectrum_l);
            spectrum.1.copy_from_slice(&self.visual_spectrum_r);
            // Pool overlapping FFT windows into a row without changing the display timeline.
            for back in (self.overlap_hop()..hop).step_by(self.overlap_hop()) {
                let Some(window_offset) = offset.checked_sub(back) else {
                    break;
                };
                self.compute_fft_internal(window_offset, sample_rate, [0.0; 2], [true; 2], |db| {
                    (db - SPECTROGRAM_FLOOR_DB).max(0.0)
                });
                for (peak, &value) in spectrum.0.iter_mut().zip(&self.visual_spectrum_l) {
                    *peak = peak.max(value);
                }
                for (peak, &value) in spectrum.1.iter_mut().zip(&self.visual_spectrum_r) {
                    *peak = peak.max(value);
                }
            }
            self.spectrogram.push_back(spectrum);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn process_incoming_stereo(
        &mut self,
        samples_l: &[f32],
        samples_r: &[f32],
        raw_stereo_l: &[f32],
        raw_stereo_r: &[f32],
        sample_rate: u32,
        target_bins: usize,
        need_spectrum: bool,
        need_goniometer: bool,
        need_octave: bool,
        dt: f32,
    ) {
        let n = samples_l.len();
        if n == 0 {
            return;
        }

        // 1. Maintain rolling sample buffers
        let buf_len = self.rolling_sample_buffer.len();
        if n >= buf_len {
            self.rolling_sample_buffer
                .copy_from_slice(&samples_l[n - buf_len..n]);
            self.rolling_sample_buffer_r
                .copy_from_slice(&samples_r[n - buf_len..n]);
        } else {
            self.rolling_sample_buffer.rotate_left(n);
            self.rolling_sample_buffer_r.rotate_left(n);
            let start = buf_len - n;
            self.rolling_sample_buffer[start..].copy_from_slice(samples_l);
            self.rolling_sample_buffer_r[start..].copy_from_slice(samples_r);
        }

        self.update_spectrogram(n, sample_rate);

        // 2. Metrics & Goniometer (always computed from genuine raw stereo)
        let mut sum_sq_l = 0.0_f32;
        let mut sum_sq_r = 0.0_f32;
        let mut sum_lr = 0.0_f32;
        let mut peak_val_l = 0.0_f32;
        let mut peak_val_r = 0.0_f32;

        const GONIOMETER_FRAMES: usize = 2048;
        let gonio_start = n.saturating_sub(GONIOMETER_FRAMES);
        if need_goniometer {
            let discard = (self.goniometer_points.len() + n).saturating_sub(GONIOMETER_FRAMES);
            self.goniometer_points
                .drain(..discard.min(self.goniometer_points.len()));
        } else {
            self.goniometer_points.clear();
        }

        for (&l, &r) in raw_stereo_l.iter().zip(raw_stereo_r) {
            sum_sq_l += l * l;
            sum_sq_r += r * r;
            sum_lr += l * r;

            let abs_l = l.abs();
            if abs_l > peak_val_l {
                peak_val_l = abs_l;
            }
            let abs_r = r.abs();
            if abs_r > peak_val_r {
                peak_val_r = abs_r;
            }
        }
        if need_goniometer {
            self.goniometer_points.extend(
                raw_stereo_l[gonio_start..]
                    .iter()
                    .zip(&raw_stereo_r[gonio_start..])
                    .map(|(&l, &r)| {
                        let x = (l - r) * std::f32::consts::FRAC_1_SQRT_2;
                        let y = (l + r) * std::f32::consts::FRAC_1_SQRT_2;
                        (x, y)
                    }),
            );
        }

        let rms_l = (sum_sq_l / n as f32).sqrt();
        let rms_r = (sum_sq_r / n as f32).sqrt();

        self.current_rms_db_l = if rms_l > 1e-6 {
            20.0 * rms_l.log10()
        } else {
            -120.0
        };
        self.current_rms_db_r = if rms_r > 1e-6 {
            20.0 * rms_r.log10()
        } else {
            -120.0
        };
        let peak_release = (-dt.clamp(0.001, 0.1) / PEAK_RELEASE_SECONDS).exp();
        self.current_peak_db_l = meter_peak(self.current_peak_db_l, peak_val_l, peak_release);
        self.current_peak_db_r = meter_peak(self.current_peak_db_r, peak_val_r, peak_release);

        // Noise gate / silence threshold (approx -50 dBFS) to prevent room/mic idle noise from jittering meters
        const SILENCE_THRESH: f32 = 0.003;

        let (target_corr, target_bal) = if rms_l < SILENCE_THRESH && rms_r < SILENCE_THRESH {
            (1.0, 0.0)
        } else {
            let denom = (sum_sq_l * sum_sq_r).sqrt();
            let corr = if denom > 1e-6 {
                (sum_lr / denom).clamp(-1.0, 1.0)
            } else {
                1.0
            };

            let total_energy = rms_l + rms_r;
            // Soft damping denominator prevents small residual noise from causing wild swings
            let raw_bal = if total_energy > 0.001 {
                (rms_r - rms_l) / (total_energy + 0.005)
            } else {
                0.0
            };

            // Deadband: within +/- 2% it is considered dead center
            let bal = if raw_bal.abs() < 0.02 {
                0.0
            } else {
                raw_bal.clamp(-1.0, 1.0)
            };

            (corr, bal)
        };

        // Smooth metrics over time (~150ms time constant) for stable, jitter-free reading
        if dt <= 0.0 {
            self.phase_correlation = target_corr;
            self.stereo_balance = target_bal;
        } else {
            let dt_clamped = dt.clamp(0.001, 0.5);
            let coeff = (-dt_clamped / 0.150).exp();
            self.phase_correlation = self.phase_correlation * coeff + target_corr * (1.0 - coeff);
            self.stereo_balance = self.stereo_balance * coeff + target_bal * (1.0 - coeff);

            // Snap to exact center when settled near zero
            if self.stereo_balance.abs() < 0.005 {
                self.stereo_balance = 0.0;
            }
            if (self.phase_correlation - 1.0).abs() < 0.005 {
                self.phase_correlation = 1.0;
            }
        }

        if need_spectrum || need_octave {
            self.update_live_spectrum(sample_rate, target_bins, need_octave, dt);
        }
    }

    pub fn update_live_spectrum(
        &mut self,
        sample_rate: u32,
        target_bins: usize,
        need_octave: bool,
        dt: f32,
    ) {
        self.ensure_bin_mapping(sample_rate, target_bins);
        let offset = self
            .rolling_sample_buffer
            .len()
            .saturating_sub(self.fft_size);
        let gain_db = self.gain_db;
        let min_db = self.min_db;
        let span_db = self.max_db - min_db;
        let (dc_l, signal_l) = signal_window(
            &self.rolling_sample_buffer[offset..],
            self.spectrum_signal[0],
        );
        let (dc_r, signal_r) = signal_window(
            &self.rolling_sample_buffer_r[offset..],
            self.spectrum_signal[1],
        );
        let signal = [signal_l, signal_r];
        self.spectrum_signal = signal;

        // Gate live levels before applying display gain. The smoother lets
        // existing peaks fall naturally while the input is quiet.
        let peaks = self.compute_fft_internal(offset, sample_rate, [dc_l, dc_r], signal, |db| {
            ((db + gain_db - min_db) / span_db).clamp(0.0, 1.0)
        });
        self.spectrum_peak_visible = peaks.map(|(_, magnitude)| magnitude > 0.0);
        self.dominant_freq = peaks
            .into_iter()
            .filter(|&(_, magnitude)| magnitude > 0.0)
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(hz, _)| hz);

        self.smoother.update_dt(&self.visual_spectrum_l, dt);
        self.smoother_r.update_dt(&self.visual_spectrum_r, dt);

        if need_octave {
            self.octave_analyzer.process_fft_mags(
                &self.raw_mags,
                &self.raw_mags_r,
                sample_rate,
                dt,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fft_steps_stop_at_both_ends() {
        let mut dsp = DspProcessor::new(8192, 100);
        dsp.next_fft_size();
        dsp.next_fft_size();
        assert_eq!(dsp.fft_size, 16384);
        dsp.set_fft_size(512);
        dsp.prev_fft_size();
        dsp.prev_fft_size();
        assert_eq!(dsp.fft_size, 256);
        dsp.set_fft_size(3000);
        dsp.prev_fft_size();
        assert_eq!(dsp.fft_size, 2048);
    }

    #[test]
    fn overlap_extends_above_75_percent_with_a_nonzero_hop() {
        let mut dsp = DspProcessor::new(2048, 100);
        dsp.overlap_percent = 75;
        assert!(dsp.step_overlap(true));
        assert_eq!(dsp.overlap_percent, 90);
        assert!(dsp.step_overlap(true));
        assert_eq!(dsp.overlap_percent, 95);
        assert!(!dsp.step_overlap(true));
        assert_eq!(dsp.overlap_hop(), 102);
        assert!(dsp.step_overlap(false));
        assert_eq!(dsp.overlap_percent, 90);
    }

    #[test]
    fn test_process_incoming_stereo_goniometer_uses_raw_stereo() {
        let mut dsp = DspProcessor::new(512, 100);
        let n = 256;
        // Mode-adjusted samples: mono (identical L and R)
        let mono_samples = vec![0.5_f32; n];
        // Raw samples: true stereo (L = +0.5, R = -0.5, out-of-phase stereo)
        let raw_l = vec![0.5_f32; n];
        let raw_r = vec![-0.5_f32; n];

        dsp.process_incoming_stereo(
            &mono_samples,
            &mono_samples,
            &raw_l,
            &raw_r,
            44100,
            64,
            false,
            true,
            false,
            0.0,
        );

        // If it used mono samples, correlation would be +1.0 and X would be 0.0.
        // With out-of-phase stereo (+0.5 and -0.5):
        // X = (0.5 - (-0.5)) * 0.7071 = 1.0 * 0.7071 > 0
        // Correlation = -1.0
        assert!(dsp.phase_correlation < -0.9);
        assert!(!dsp.goniometer_points.is_empty());
        let (x, y) = dsp.goniometer_points[0];
        assert!(x.abs() > 0.5);
        assert!(y.abs() < 1e-4);
    }

    #[test]
    fn goniometer_window_is_independent_of_audio_chunk_boundaries() {
        let signal: Vec<f32> = (0..2560).map(|i| i as f32 / 2560.0).collect();
        let mut whole = DspProcessor::new(512, 100);
        let mut split = DspProcessor::new(512, 100);
        let feed = |dsp: &mut DspProcessor, chunk_size| {
            for samples in signal.chunks(chunk_size) {
                dsp.process_incoming_stereo(
                    samples, samples, samples, samples, 48000, 256, false, true, false, 0.0,
                );
            }
        };
        feed(&mut whole, signal.len());
        feed(&mut split, 511);
        assert_eq!(whole.goniometer_points.len(), 2048);
        assert_eq!(whole.goniometer_points, split.goniometer_points);
    }

    #[test]
    fn test_stereo_balance_silence_no_jitter() {
        let mut dsp = DspProcessor::new(512, 100);
        let n = 256;
        // Low-level noise below -66 dBFS threshold (e.g. 0.0001 and 0.0002)
        let noise_l = vec![0.0001_f32; n];
        let noise_r = vec![0.0002_f32; n];

        for _ in 0..10 {
            dsp.process_incoming_stereo(
                &noise_l, &noise_r, &noise_l, &noise_r, 44100, 64, false, false, false, 0.01,
            );
        }

        // In silence, balance must stay exactly 0.0 (center) and correlation at 1.0
        assert_eq!(dsp.stereo_balance, 0.0);
        assert_eq!(dsp.phase_correlation, 1.0);
    }

    #[test]
    fn spectrogram_uses_audio_sample_boundaries() {
        let signal: Vec<f32> = (0..4400)
            .map(|i| (std::f32::consts::TAU * 1000.0 * i as f32 / 48000.0).sin())
            .collect();
        let silence = vec![0.0; signal.len()];
        let mut whole = DspProcessor::new(512, 100);
        let mut split = DspProcessor::new(512, 100);
        let feed = |dsp: &mut DspProcessor, chunk_size| {
            for (l, r) in signal.chunks(chunk_size).zip(silence.chunks(chunk_size)) {
                dsp.process_incoming_stereo(l, r, l, r, 48000, 256, false, false, false, 0.0);
            }
        };
        feed(&mut whole, signal.len());
        feed(&mut split, 511);

        assert_eq!(whole.spectrogram.len(), 2);
        assert_eq!(whole.samples_since_spectrum, 560);
        assert_eq!(whole.spectrogram, split.spectrogram);
        assert!(whole
            .spectrogram_row(24, 25, 1, false)
            .iter()
            .any(|&v| v > 0.5));
        assert!(whole
            .spectrogram_row(24, 25, 1, true)
            .iter()
            .all(|&v| v == 0.0));
        split.reset_stream();
        assert!(split.spectrogram.is_empty());
        assert_eq!(split.samples_since_spectrum, 0);
    }

    #[test]
    fn long_spectrogram_keeps_transients_stable_between_pixel_scrolls() {
        let mut dsp = DspProcessor::new(2048, 100);
        for index in 0..76 {
            let mut left = vec![0.0; SPECTROGRAM_BINS];
            if index == 29 {
                left[100] = 90.0;
            }
            dsp.spectrogram
                .push_back((left, vec![0.0; SPECTROGRAM_BINS]));
            dsp.spectrogram_rows_written += 1;

            // At 30 seconds and 30 display rows, each bucket spans 25 FFT
            // rows. A one-frame transient persists throughout the next bucket.
            if (50..75).contains(&index) {
                assert_eq!(dsp.spectrogram_row(28, 30, 30, false)[100], 90.0);
                assert_eq!(dsp.spectrogram_row(28, 30, 30, true)[100], 0.0);
                let expected_phase = (index - 50) as f32 / 25.0;
                assert_eq!(dsp.spectrogram_scroll_phase(30, 30, 48_000), expected_phase);
            }
        }

        assert_eq!(dsp.spectrogram_row(28, 30, 30, false)[100], 0.0);
        assert_eq!(dsp.spectrogram_row(27, 30, 30, false)[100], 90.0);
    }

    #[test]
    fn level_meter_peaks_rise_immediately_and_decay_with_elapsed_time() {
        let start = meter_peak(METER_SILENCE_DB, 1.0, 0.99);
        assert_eq!(start, 0.0);
        let half_step = (-0.05 / PEAK_RELEASE_SECONDS).exp();
        let half = meter_peak(start, 0.0, half_step);
        let full = meter_peak(start, 0.0, (-0.1 / PEAK_RELEASE_SECONDS).exp());
        assert!(start > half && half > full && full > METER_SILENCE_DB);
        assert!((meter_peak(half, 0.0, half_step) - full).abs() < 0.0001);
        assert_eq!(meter_peak(full, 1.0, half_step), 0.0);
    }

    #[test]
    fn reset_clears_all_graph_histories() {
        let signal: Vec<f32> = (0..4096)
            .map(|i| (std::f32::consts::TAU * 1300.0 * i as f32 / 48000.0).sin())
            .collect();
        let mut dsp = DspProcessor::new(2048, 100);
        dsp.process_incoming_stereo(
            &signal, &signal, &signal, &signal, 48000, 256, true, true, true, 0.1,
        );
        assert!(!dsp.spectrogram.is_empty());
        assert!(!dsp.goniometer_points.is_empty());
        assert!(dsp.smoother.peaks.iter().any(|&v| v > 0.0));
        assert!(dsp.octave_analyzer.peaks.iter().any(|&v| v > 0.0));

        dsp.reset_stream();

        assert!(dsp.spectrogram.is_empty());
        assert!(dsp.goniometer_points.is_empty());
        for graph in [
            &dsp.smoother.peaks,
            &dsp.smoother_r.peaks,
            &dsp.octave_analyzer.peaks,
            &dsp.octave_analyzer.peaks_r,
        ] {
            assert!(graph.iter().all(|&v| v == 0.0));
        }
        assert_eq!(dsp.dominant_freq, None);
        assert!(dsp.rolling_sample_buffer.iter().all(|&v| v == 0.0));
    }

    #[test]
    fn gain_recolors_existing_spectrogram_without_clipping_history() {
        let signal: Vec<f32> = (0..4096)
            .map(|i| (std::f32::consts::TAU * 1000.0 * i as f32 / 48000.0).sin() * 0.0001)
            .collect();
        let mut dsp = DspProcessor::new(2048, 100);
        dsp.gain_db = 40.0;
        dsp.process_incoming_stereo(
            &signal, &signal, &signal, &signal, 48000, 256, false, false, false, 0.0,
        );

        let peak = dsp
            .spectrogram_row(24, 25, 1, false)
            .iter()
            .copied()
            .fold(0.0_f32, f32::max);
        assert!(dsp.spectrogram_level(peak) > 0.25);
        dsp.gain_db = 0.0;
        assert_eq!(dsp.spectrogram_level(peak), 0.0);
        dsp.gain_db = 40.0;
        assert!(dsp.spectrogram_level(peak) > 0.25);
        assert_eq!(dsp.spectrogram_level(0.0), 0.0);
    }

    #[test]
    fn spectrum_gates_idle_noise_at_any_gain_and_recovers_on_a_right_channel_tone() {
        let mut dsp = DspProcessor::new(2048, 100);
        dsp.gain_db = 40.0;
        // A DC offset with low-level varying noise should still count as silence.
        let noise: Vec<f32> = (0..4096)
            .map(|i| 0.01 + ((i * 13 % 97) as f32 / 96.0 - 0.5) * 0.00006)
            .collect();
        let tone: Vec<f32> = (0..4096)
            .map(|i| 0.01 + 0.001 * (std::f32::consts::TAU * 1000.0 * i as f32 / 48000.0).sin())
            .collect();
        let feed = |dsp: &mut DspProcessor, right: &[f32]| {
            dsp.process_incoming_stereo(
                &noise, right, &noise, right, 48000, 256, true, false, false, 0.05,
            );
        };

        feed(&mut dsp, &noise);
        assert_eq!(dsp.dominant_freq, None);
        assert_eq!(dsp.spectrum_signal, [false, false]);
        assert!(dsp.smoother_r.values.iter().all(|&value| value == 0.0));

        feed(&mut dsp, &tone);
        assert_eq!(dsp.spectrum_signal, [false, true]);
        assert!((dsp.dominant_freq.unwrap() - 1000.0).abs() < 24.0);
        let before = dsp.smoother_r.peaks.iter().copied().fold(0.0, f32::max);

        feed(&mut dsp, &noise);
        assert_eq!(dsp.dominant_freq, None);
        let after = dsp.smoother_r.peaks.iter().copied().fold(0.0, f32::max);
        assert!(after > 0.0 && after < before);
    }

    #[test]
    fn broadband_noise_can_be_drawn_without_claiming_a_peak_frequency() {
        let mut state = 42_u32;
        let noise: Vec<_> = (0..4096)
            .map(|_| {
                state = state.wrapping_mul(1664525).wrapping_add(1013904223);
                (state as f32 / u32::MAX as f32 - 0.5) * 0.03
            })
            .collect();

        let mut dsp = DspProcessor::new(2048, 100);
        dsp.process_incoming_stereo(
            &noise, &noise, &noise, &noise, 48000, 256, true, false, false, 0.05,
        );
        assert_eq!(dsp.spectrum_signal, [true; 2]);
        assert!(!dsp.spectrum_has_peak(0));
        assert_eq!(dsp.dominant_freq, None);
        assert!(dsp.smoother.values.iter().any(|&value| value > 0.0));
    }

    #[test]
    fn spectrum_gate_uses_hysteresis_near_the_noise_floor() {
        assert!(!signal_window(&[-0.00035, 0.00035], false).1);
        assert!(signal_window(&[-0.00035, 0.00035], true).1);
        assert!(!signal_window(&[-0.00010, 0.00010], true).1);
    }

    #[test]
    fn test_lazy_fft_skips_when_not_needed() {
        let mut dsp = DspProcessor::new(512, 100);
        let n = 256;
        let test_l: Vec<_> = (0..n).map(|i| (i as f32 * 0.2).sin() * 0.8).collect();
        let test_r = test_l.clone();

        // Process with need_spectrum = false, need_octave = false (e.g. in Oscilloscope or Goniometer view)
        dsp.process_incoming_stereo(
            &test_l, &test_r, &test_l, &test_r, 44100, 64, false, false, false, 0.01,
        );

        // FFT was skipped: dominant_freq is absent, and smoother has not been initialized with non-zero bins
        assert_eq!(dsp.dominant_freq, None);
        assert!(dsp.smoother.values.iter().all(|&v| v == 0.0));

        // Now process with need_spectrum = true
        dsp.process_incoming_stereo(
            &test_l, &test_r, &test_l, &test_r, 44100, 64, true, false, false, 0.01,
        );

        // FFT was executed: smoother now has values
        assert!(dsp.smoother.values.iter().any(|&v| v > 0.0));
    }
}
