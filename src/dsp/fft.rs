use serde::{Deserialize, Serialize};
use std::f32::consts::PI;

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum FftWindow {
    Hann,
    Hamming,
    BlackmanHarris,
    Rectangular,
}

impl FftWindow {
    pub fn next(&self) -> Self {
        match self {
            FftWindow::Hann => FftWindow::Hamming,
            FftWindow::Hamming => FftWindow::BlackmanHarris,
            FftWindow::BlackmanHarris => FftWindow::Rectangular,
            FftWindow::Rectangular => FftWindow::Hann,
        }
    }

    pub fn name(&self) -> &'static str {
        match self {
            FftWindow::Hann => "Hann",
            FftWindow::Hamming => "Hamming",
            FftWindow::BlackmanHarris => "Blackman-Harris",
            FftWindow::Rectangular => "Rectangular",
        }
    }

    pub fn generate_window(&self, size: usize) -> Vec<f32> {
        let mut window = vec![0.0; size];
        if size == 0 {
            return window;
        }
        let n = (size - 1) as f32;

        match self {
            FftWindow::Hann => {
                for (i, w) in window.iter_mut().enumerate() {
                    *w = 0.5 * (1.0 - (2.0 * PI * i as f32 / n).cos());
                }
            }
            FftWindow::Hamming => {
                for (i, w) in window.iter_mut().enumerate() {
                    *w = 0.54 - 0.46 * (2.0 * PI * i as f32 / n).cos();
                }
            }
            FftWindow::BlackmanHarris => {
                let a0 = 0.35875;
                let a1 = 0.48829;
                let a2 = 0.14128;
                let a3 = 0.01168;
                for (i, w) in window.iter_mut().enumerate() {
                    let idx = i as f32 / n;
                    *w = a0 - a1 * (2.0 * PI * idx).cos() + a2 * (4.0 * PI * idx).cos()
                        - a3 * (6.0 * PI * idx).cos();
                }
            }
            FftWindow::Rectangular => {
                window.fill(1.0);
            }
        }
        window
    }
}
