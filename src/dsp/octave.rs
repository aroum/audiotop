use serde::{Deserialize, Serialize};

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum OctaveFraction {
    Full,    // 1/1 Octave (10 bands)
    Third,   // 1/3 Octave (31 bands)
    Sixth,   // 1/6 Octave (61 bands)
    Twelfth, // 1/12 Octave (121 bands)
}

impl OctaveFraction {
    pub fn next(&self) -> Self {
        match self {
            OctaveFraction::Full => OctaveFraction::Third,
            OctaveFraction::Third => OctaveFraction::Sixth,
            OctaveFraction::Sixth => OctaveFraction::Twelfth,
            OctaveFraction::Twelfth => OctaveFraction::Full,
        }
    }

    pub fn name(&self) -> &'static str {
        match self {
            OctaveFraction::Full => "1/1 Oct",
            OctaveFraction::Third => "1/3 Oct",
            OctaveFraction::Sixth => "1/6 Oct",
            OctaveFraction::Twelfth => "1/12 Oct",
        }
    }

    /// Generate center frequencies and fractional bandwidth boundaries [f_low, f_high]
    pub fn generate_bands(&self) -> Vec<(f32, f32, f32)> {
        // Base reference frequency: 1000 Hz
        let f_ref = 1000.0_f32;
        let n_per_oct = match self {
            OctaveFraction::Full => 1.0,
            OctaveFraction::Third => 3.0,
            OctaveFraction::Sixth => 6.0,
            OctaveFraction::Twelfth => 12.0,
        };

        let factor = 2.0_f32.powf(1.0 / (2.0 * n_per_oct));

        // Generate from ~20 Hz to 20000 Hz
        let min_idx = (-5.0 * n_per_oct).round() as isize; // ~31 Hz for 1/1
        let max_idx = (4.5 * n_per_oct).round() as isize; // ~16 kHz for 1/1

        let mut bands = Vec::new();
        for i in min_idx..=max_idx {
            let f_center = f_ref * 2.0_f32.powf(i as f32 / n_per_oct);
            if f_center < 16.0 || f_center > 22000.0 {
                continue;
            }
            let f_low = f_center / factor;
            let f_high = f_center * factor;
            bands.push((f_center, f_low, f_high));
        }

        bands
    }
}

pub struct OctaveAnalyzer {
    pub fraction: OctaveFraction,
    pub bands: Vec<(f32, f32, f32)>, // (center, low, high)
    pub values: Vec<f32>,
    pub peaks: Vec<f32>,
    pub values_r: Vec<f32>,
    pub peaks_r: Vec<f32>,
}

impl OctaveAnalyzer {
    pub fn new(fraction: OctaveFraction) -> Self {
        let bands = fraction.generate_bands();
        let len = bands.len();
        Self {
            fraction,
            bands,
            values: vec![0.0; len],
            peaks: vec![0.0; len],
            values_r: vec![0.0; len],
            peaks_r: vec![0.0; len],
        }
    }

    pub fn set_fraction(&mut self, frac: OctaveFraction) {
        if self.fraction != frac {
            self.fraction = frac;
            self.bands = frac.generate_bands();
            let len = self.bands.len();
            self.values = vec![0.0; len];
            self.peaks = vec![0.0; len];
            self.values_r = vec![0.0; len];
            self.peaks_r = vec![0.0; len];
        }
    }

    pub fn cycle_fraction(&mut self) {
        self.set_fraction(self.fraction.next());
    }

    /// Process power magnitudes from FFT raw bins into fractional octave bands
    pub fn process_fft_mags(
        &mut self,
        raw_mags_l: &[f32],
        raw_mags_r: &[f32],
        sample_rate: u32,
        dt: f32,
    ) {
        let num_bins = raw_mags_l.len();
        if num_bins == 0 || sample_rate == 0 {
            return;
        }

        let hz_per_bin = (sample_rate as f32 / 2.0) / num_bins as f32;
        let num_bands = self.bands.len();

        let attack_coeff = (-dt / 0.04).exp(); // 40ms attack
        let decay_coeff = (-dt / 0.35).exp(); // 350ms decay
        let peak_decay_coeff = (-dt / 1.5).exp(); // 1.5s peak decay

        for b in 0..num_bands {
            let (_fc, f_low, f_high) = self.bands[b];
            let bin_start = ((f_low / hz_per_bin).floor() as usize).min(num_bins.saturating_sub(1));
            let bin_end = ((f_high / hz_per_bin).ceil() as usize)
                .min(num_bins)
                .max(bin_start + 1);

            let mut sum_l = 0.0_f32;
            let mut sum_r = 0.0_f32;
            let mut count = 0;

            for i in bin_start..bin_end {
                sum_l += raw_mags_l[i] * raw_mags_l[i];
                if i < raw_mags_r.len() {
                    sum_r += raw_mags_r[i] * raw_mags_r[i];
                }
                count += 1;
            }

            let band_val_l = if count > 0 {
                (sum_l / count as f32).sqrt()
            } else {
                0.0
            };
            let band_val_r = if count > 0 {
                (sum_r / count as f32).sqrt()
            } else {
                0.0
            };

            // Smooth Left
            let cur_l = self.values[b];
            let smoothed_l = if band_val_l > cur_l {
                cur_l * attack_coeff + band_val_l * (1.0 - attack_coeff)
            } else {
                cur_l * decay_coeff + band_val_l * (1.0 - decay_coeff)
            };
            self.values[b] = smoothed_l;
            if smoothed_l >= self.peaks[b] {
                self.peaks[b] = smoothed_l;
            } else {
                self.peaks[b] = self.peaks[b] * peak_decay_coeff;
            }

            // Smooth Right
            let cur_r = self.values_r[b];
            let smoothed_r = if band_val_r > cur_r {
                cur_r * attack_coeff + band_val_r * (1.0 - attack_coeff)
            } else {
                cur_r * decay_coeff + band_val_r * (1.0 - decay_coeff)
            };
            self.values_r[b] = smoothed_r;
            if smoothed_r >= self.peaks_r[b] {
                self.peaks_r[b] = smoothed_r;
            } else {
                self.peaks_r[b] = self.peaks_r[b] * peak_decay_coeff;
            }
        }
    }
}
