use serde::{Deserialize, Serialize};

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum FrequencyScale {
    Logarithmic,
    Linear,
    Mel,
}

impl FrequencyScale {
    pub fn next(&self) -> Self {
        match self {
            FrequencyScale::Logarithmic => FrequencyScale::Linear,
            FrequencyScale::Linear => FrequencyScale::Mel,
            FrequencyScale::Mel => FrequencyScale::Logarithmic,
        }
    }

    pub fn name(&self) -> &'static str {
        match self {
            FrequencyScale::Logarithmic => "Log",
            FrequencyScale::Linear => "Linear",
            FrequencyScale::Mel => "Mel",
        }
    }

    /// Map a normalized visual column t in [0, 1] to frequency (Hz)
    pub fn map_to_freq(&self, t: f32, min_freq: f32, max_freq: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        match self {
            FrequencyScale::Linear => min_freq + t * (max_freq - min_freq),
            FrequencyScale::Logarithmic => {
                let min_f = min_freq.max(10.0);
                let log_min = min_f.ln();
                let log_max = max_freq.max(min_f + 1.0).ln();
                (log_min + t * (log_max - log_min)).exp()
            }
            FrequencyScale::Mel => {
                let hz_to_mel = |hz: f32| 2595.0 * (1.0 + hz / 700.0).log10();
                let mel_to_hz = |mel: f32| 700.0 * (10.0_f32.powf(mel / 2595.0) - 1.0);
                let mel_min = hz_to_mel(min_freq);
                let mel_max = hz_to_mel(max_freq);
                mel_to_hz(mel_min + t * (mel_max - mel_min))
            }
        }
    }

    /// Map a frequency (Hz) to normalized visual column t in [0, 1]
    pub fn freq_to_t(&self, freq: f32, min_freq: f32, max_freq: f32) -> f32 {
        let freq = freq.clamp(min_freq, max_freq);
        match self {
            FrequencyScale::Linear => {
                if max_freq <= min_freq {
                    0.0
                } else {
                    (freq - min_freq) / (max_freq - min_freq)
                }
            }
            FrequencyScale::Logarithmic => {
                let min_f = min_freq.max(10.0);
                let max_f = max_freq.max(min_f + 1.0);
                let log_min = min_f.ln();
                let log_max = max_f.ln();
                let log_f = freq.max(min_f).ln();
                ((log_f - log_min) / (log_max - log_min)).clamp(0.0, 1.0)
            }
            FrequencyScale::Mel => {
                let hz_to_mel = |hz: f32| 2595.0 * (1.0 + hz / 700.0).log10();
                let mel_min = hz_to_mel(min_freq);
                let mel_max = hz_to_mel(max_freq);
                let mel = hz_to_mel(freq);
                if mel_max <= mel_min {
                    0.0
                } else {
                    ((mel - mel_min) / (mel_max - mel_min)).clamp(0.0, 1.0)
                }
            }
        }
    }

    /// Resample FFT spectrum magnitudes into `target_bins` according to this scale
    #[allow(dead_code)]
    pub fn resample_spectrum(
        &self,
        fft_mags: &[f32],
        sample_rate: u32,
        target_bins: usize,
        min_freq: f32,
        max_freq: f32,
        interpolate: bool,
    ) -> Vec<f32> {
        let table = BinMappingTable::new(
            *self,
            fft_mags.len(),
            sample_rate,
            target_bins,
            min_freq,
            max_freq,
            interpolate,
        );
        let mut output = vec![0.0; target_bins];
        table.resample_into(fft_mags, &mut output);
        output
    }

    /// Returns suitable frequency axis tick values and labels based on the active scale and available width.
    pub fn get_axis_ticks(&self, min_freq: f32, max_freq: f32, width: u16) -> Vec<(f32, String)> {
        if width < 8 {
            return Vec::new();
        }

        let format_freq = |f: f32| -> String {
            if f >= 1000.0 {
                let k = f / 1000.0;
                if (k.fract() - 0.0).abs() < 0.01 {
                    format!("{:.0}k", k)
                } else {
                    format!("{:.1}k", k)
                }
            } else {
                format!("{:.0}", f)
            }
        };

        let total_w = width.saturating_sub(1) as f32;

        struct Placed {
            freq: f32,
            label: String,
            start_x: f32,
            end_x: f32,
        }

        let mut placed: Vec<Placed> = Vec::new();

        let try_place = |freq: f32, placed: &mut Vec<Placed>, scale: &FrequencyScale| {
            let label = format_freq(freq);
            let t = scale.freq_to_t(freq, min_freq, max_freq);
            let len = label.len() as f32;
            let center_x = t * total_w;
            let mut start_x = center_x - len / 2.0;
            let mut end_x = start_x + len;

            if start_x < 0.0 {
                start_x = 0.0;
                end_x = len;
            }
            if end_x > total_w {
                end_x = total_w;
                start_x = (total_w - len).max(0.0);
            }

            // Require at least 1.5 characters padding between tick labels
            for p in placed.iter() {
                let overlap = !(end_x + 1.5 < p.start_x || start_x > p.end_x + 1.5);
                if overlap {
                    return;
                }
            }

            placed.push(Placed {
                freq,
                label,
                start_x,
                end_x,
            });
        };

        match self {
            FrequencyScale::Linear => {
                let span = max_freq - min_freq;
                // Tier 1: Boundaries
                try_place(min_freq, &mut placed, self);
                try_place(max_freq, &mut placed, self);

                if span >= 8000.0 {
                    let round_to = |f: f32, step: f32| (f / step).round() * step;
                    // Tier 2: Midpoint (10k)
                    try_place(round_to(min_freq + span * 0.5, 1000.0), &mut placed, self);
                    // Tier 3: Quarters (5k, 15k)
                    try_place(round_to(min_freq + span * 0.25, 1000.0), &mut placed, self);
                    try_place(round_to(min_freq + span * 0.75, 1000.0), &mut placed, self);
                    // Tier 4: Eighths (2.5k, 7.5k, 12.5k, 17.5k)
                    try_place(round_to(min_freq + span * 0.125, 500.0), &mut placed, self);
                    try_place(round_to(min_freq + span * 0.375, 500.0), &mut placed, self);
                    try_place(round_to(min_freq + span * 0.625, 500.0), &mut placed, self);
                    try_place(round_to(min_freq + span * 0.875, 500.0), &mut placed, self);
                } else {
                    try_place(min_freq + span * 0.5, &mut placed, self);
                    try_place(min_freq + span * 0.25, &mut placed, self);
                    try_place(min_freq + span * 0.75, &mut placed, self);
                }
            }
            FrequencyScale::Logarithmic => {
                // Tier 1: Boundaries
                try_place(min_freq, &mut placed, self);
                try_place(max_freq, &mut placed, self);

                // Tier 2: 1 kHz standard reference
                if 1000.0 > min_freq && 1000.0 < max_freq {
                    try_place(1000.0, &mut placed, self);
                }

                // Tier 3: Standard audio decades 100 Hz and 10 kHz
                if 100.0 > min_freq && 100.0 < max_freq {
                    try_place(100.0, &mut placed, self);
                }
                if 10000.0 > min_freq && 10000.0 < max_freq {
                    try_place(10000.0, &mut placed, self);
                }

                // Tier 4: Standard audio half-decades 500 Hz and 5 kHz (replaces awkward 6k)
                if 500.0 > min_freq && 500.0 < max_freq {
                    try_place(500.0, &mut placed, self);
                }
                if 5000.0 > min_freq && 5000.0 < max_freq {
                    try_place(5000.0, &mut placed, self);
                }

                // Tier 5: Secondary standard octaves 50 Hz, 250 Hz, 2 kHz
                if 50.0 > min_freq && 50.0 < max_freq {
                    try_place(50.0, &mut placed, self);
                }
                if 250.0 > min_freq && 250.0 < max_freq {
                    try_place(250.0, &mut placed, self);
                }
                if 2000.0 > min_freq && 2000.0 < max_freq {
                    try_place(2000.0, &mut placed, self);
                }
            }
            FrequencyScale::Mel => {
                try_place(min_freq, &mut placed, self);
                try_place(max_freq, &mut placed, self);

                let candidates = [1000.0, 300.0, 4000.0, 10000.0, 100.0, 600.0, 2000.0, 7000.0];
                for &f in &candidates {
                    if f > min_freq && f < max_freq {
                        try_place(f, &mut placed, self);
                    }
                }
            }
        }

        placed.sort_by(|a, b| a.freq.partial_cmp(&b.freq).unwrap());
        placed.into_iter().map(|p| (p.freq, p.label)).collect()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BinResampleOp {
    Interpolate { b0: usize, b1: usize, frac: f32 },
    Range { bin_start: usize, bin_end: usize },
}

/// Precomputed frequency-to-bin lookup table to eliminate transcendental math in the rendering loop
#[derive(Clone, Debug, PartialEq)]
pub struct BinMappingTable {
    pub scale: FrequencyScale,
    pub num_fft_bins: usize,
    pub sample_rate: u32,
    pub target_bins: usize,
    pub min_freq: f32,
    pub max_freq: f32,
    pub interpolate: bool,
    pub ops: Vec<BinResampleOp>,
}

impl BinMappingTable {
    pub fn new(
        scale: FrequencyScale,
        num_fft_bins: usize,
        sample_rate: u32,
        target_bins: usize,
        min_freq: f32,
        max_freq: f32,
        interpolate: bool,
    ) -> Self {
        if target_bins == 0 || num_fft_bins == 0 {
            return Self {
                scale,
                num_fft_bins,
                sample_rate,
                target_bins,
                min_freq,
                max_freq,
                interpolate,
                ops: Vec::new(),
            };
        }

        let nyquist = sample_rate as f32 / 2.0;
        let actual_max_freq = max_freq.min(nyquist);
        let mut ops = Vec::with_capacity(target_bins);

        for i in 0..target_bins {
            let t_center = (i as f32 + 0.5) / target_bins as f32;
            let t_start = i as f32 / target_bins as f32;
            let t_end = (i + 1) as f32 / target_bins as f32;

            let f_start = scale.map_to_freq(t_start, min_freq, actual_max_freq);
            let f_end = scale.map_to_freq(t_end, min_freq, actual_max_freq);
            let f_center = scale.map_to_freq(t_center, min_freq, actual_max_freq);

            let bin_start = ((f_start / nyquist) * num_fft_bins as f32).floor() as usize;
            let bin_end = (((f_end / nyquist) * num_fft_bins as f32).ceil() as usize)
                .max(bin_start + 1)
                .min(num_fft_bins);

            if interpolate && bin_end - bin_start <= 1 {
                let exact_bin = (f_center / nyquist) * num_fft_bins as f32;
                let b0 = (exact_bin.floor() as usize).min(num_fft_bins.saturating_sub(1));
                let b1 = (b0 + 1).min(num_fft_bins.saturating_sub(1));
                let frac = (exact_bin - b0 as f32).clamp(0.0, 1.0);
                ops.push(BinResampleOp::Interpolate { b0, b1, frac });
            } else {
                ops.push(BinResampleOp::Range { bin_start, bin_end });
            }
        }

        Self {
            scale,
            num_fft_bins,
            sample_rate,
            target_bins,
            min_freq,
            max_freq,
            interpolate,
            ops,
        }
    }

    pub fn resample_into(&self, fft_mags: &[f32], output: &mut [f32]) {
        let num_fft_bins = fft_mags.len();
        let target_len = output.len().min(self.ops.len());

        for i in 0..target_len {
            match self.ops[i] {
                BinResampleOp::Interpolate { b0, b1, frac } => {
                    let v0 = if b0 < num_fft_bins { fft_mags[b0] } else { 0.0 };
                    let v1 = if b1 < num_fft_bins { fft_mags[b1] } else { 0.0 };
                    output[i] = v0 * (1.0 - frac) + v1 * frac;
                }
                BinResampleOp::Range { bin_start, bin_end } => {
                    let mut max_val = 0.0_f32;
                    let mut sum_val = 0.0_f32;
                    let mut count = 0;

                    let end = bin_end.min(num_fft_bins);
                    for b in bin_start..end {
                        let v = fft_mags[b];
                        if v > max_val {
                            max_val = v;
                        }
                        sum_val += v;
                        count += 1;
                    }

                    output[i] = if count > 0 {
                        0.7 * max_val + 0.3 * (sum_val / count as f32)
                    } else if bin_start < num_fft_bins {
                        fft_mags[bin_start]
                    } else {
                        0.0
                    };
                }
            }
        }
    }

    pub fn matches(
        &self,
        scale: FrequencyScale,
        num_fft_bins: usize,
        sample_rate: u32,
        target_bins: usize,
        min_freq: f32,
        max_freq: f32,
        interpolate: bool,
    ) -> bool {
        self.scale == scale
            && self.num_fft_bins == num_fft_bins
            && self.sample_rate == sample_rate
            && self.target_bins == target_bins
            && self.min_freq == min_freq
            && self.max_freq == max_freq
            && self.interpolate == interpolate
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_linear_axis_ticks() {
        let scale = FrequencyScale::Linear;
        let ticks = scale.get_axis_ticks(20.0, 20000.0, 60);

        // Linear mode must produce evenly spaced round kHz markers (e.g. 5k, 10k, 15k, 20k)
        let labels: Vec<&str> = ticks.iter().map(|(_, l)| l.as_str()).collect();
        assert!(labels.contains(&"20") || labels.contains(&"0"));
        assert!(labels.contains(&"10k"));
        assert!(labels.contains(&"20k"));

        // Must strictly not have 6k in standard linear mode
        assert!(!labels.contains(&"6k"));

        // Must be strictly increasing
        for w in ticks.windows(2) {
            assert!(w[0].0 < w[1].0);
        }
    }

    #[test]
    fn test_logarithmic_axis_ticks_no_6k() {
        let scale = FrequencyScale::Logarithmic;
        let ticks = scale.get_axis_ticks(20.0, 20000.0, 70);

        let labels: Vec<&str> = ticks.iter().map(|(_, l)| l.as_str()).collect();
        // Check standard decade milestones
        assert!(labels.contains(&"1k"));
        assert!(labels.contains(&"20k"));

        // Crucial test: 6k must NOT appear, 5k or 10k should appear instead
        assert!(
            !labels.contains(&"6k"),
            "Logarithmic scale must not use awkward 6k marker"
        );

        // Must be strictly increasing
        for w in ticks.windows(2) {
            assert!(w[0].0 < w[1].0);
        }
    }

    #[test]
    fn interpolation_changes_narrow_frequency_columns() {
        let values: Vec<_> = (0..64).map(|bin| bin as f32).collect();
        let scale = FrequencyScale::Logarithmic;
        let smooth = scale.resample_spectrum(&values, 48000, 256, 20.0, 20000.0, true);
        let discrete = scale.resample_spectrum(&values, 48000, 256, 20.0, 20000.0, false);
        assert!(smooth
            .iter()
            .zip(discrete)
            .any(|(a, b)| (a - b).abs() > 0.01));
    }

    #[test]
    fn test_bin_mapping_table_matches_resample_spectrum() {
        let test_mags: Vec<f32> = (0..1024).map(|i| (i as f32 / 1024.0).sin().abs()).collect();
        let scales = [
            FrequencyScale::Linear,
            FrequencyScale::Logarithmic,
            FrequencyScale::Mel,
        ];
        for scale in scales {
            for interpolate in [true, false] {
                let direct =
                    scale.resample_spectrum(&test_mags, 48000, 256, 20.0, 20000.0, interpolate);
                let table =
                    BinMappingTable::new(scale, 1024, 48000, 256, 20.0, 20000.0, interpolate);
                let mut cached = vec![0.0; 256];
                table.resample_into(&test_mags, &mut cached);
                assert_eq!(direct, cached);
            }
        }
    }
}
