pub mod dashboard;
pub mod device_modal;
pub mod goniometer;
pub mod isometric;
pub mod octave;
pub mod oscilloscope;
pub mod spectrum;
pub mod waterfall;

fn peak_label(frequency: Option<f32>) -> String {
    let value = frequency.map_or_else(|| "—".to_string(), |hz| format!("{hz:.0}Hz"));
    format!("Peak:{value:>9}")
}

fn column_peak(values: &[f32], column: usize, width: usize) -> f32 {
    if values.is_empty() || column >= width {
        return 0.0;
    }
    let start = column * values.len() / width;
    let end = ((column + 1) * values.len() / width).max(start + 1);
    values[start..end].iter().copied().fold(0.0, f32::max)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn peak_readout_uses_the_same_columns_with_or_without_a_signal() {
        for frequency in [None, Some(20.0), Some(1_000.0), Some(20_000.0)] {
            let label = ratatui::text::Line::raw(format!("[{}]", peak_label(frequency)));
            assert_eq!(label.width(), 16);
        }
    }

    #[test]
    fn narrow_graph_keeps_peaks_from_every_frequency_bin() {
        let bins = [0.0, 0.9, 0.0, 0.0, 0.7];
        assert_eq!(column_peak(&bins, 0, 2), 0.9);
        assert_eq!(column_peak(&bins, 1, 2), 0.7);
    }
}
