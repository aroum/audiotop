pub const PEAK_RELEASE_SECONDS: f32 = 1.2;

pub struct SpectrumSmoother {
    pub values: Vec<f32>,
    pub peaks: Vec<f32>,
}

impl SpectrumSmoother {
    pub fn new(size: usize) -> Self {
        Self {
            values: vec![0.0; size],
            peaks: vec![0.0; size],
        }
    }

    pub fn resize(&mut self, new_size: usize) {
        self.values.resize(new_size, 0.0);
        self.peaks.resize(new_size, 0.0);
    }

    /// Update with delta time (dt) for stable, frame-rate independent jitter-free smoothing
    pub fn update_dt(&mut self, new_values: &[f32], dt: f32) {
        if self.values.len() != new_values.len() {
            self.resize(new_values.len());
        }

        let dt_clamped = dt.clamp(0.001, 0.1);
        // Exponential time constants: 35ms attack, 300ms decay, 1.2s peak decay
        let attack_coeff = (-dt_clamped / 0.035).exp();
        let decay_coeff = (-dt_clamped / 0.300).exp();
        let peak_decay_coeff = (-dt_clamped / PEAK_RELEASE_SECONDS).exp();

        for i in 0..new_values.len() {
            let target = new_values[i];
            let current = self.values[i];

            let smoothed = if target > current {
                current * attack_coeff + target * (1.0 - attack_coeff)
            } else {
                current * decay_coeff + target * (1.0 - decay_coeff)
            };

            self.values[i] = smoothed.max(0.0);

            // Peak hold calculation
            if smoothed >= self.peaks[i] {
                self.peaks[i] = smoothed;
            } else {
                self.peaks[i] = (self.peaks[i] * peak_decay_coeff).max(0.0);
            }
        }
    }
}
