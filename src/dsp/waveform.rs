use std::collections::VecDeque;
use std::ops::Range;

use crate::audio::stream::StereoFrame;

const BLOCK_SAMPLES: usize = 64;

#[derive(Clone, Copy)]
struct Peaks {
    low: StereoFrame,
    high: StereoFrame,
}

impl Peaks {
    fn new(frame: StereoFrame) -> Self {
        Self {
            low: frame,
            high: frame,
        }
    }

    fn include(&mut self, frame: StereoFrame) {
        for (channel, sample) in frame.into_iter().enumerate() {
            self.low[channel] = self.low[channel].min(sample);
            self.high[channel] = self.high[channel].max(sample);
        }
    }
}

#[derive(Default)]
pub struct Waveform {
    frames: VecDeque<StereoFrame>,
    peaks: VecDeque<Peaks>,
    first: usize,
}

impl Waveform {
    pub fn len(&self) -> usize {
        self.frames.len()
    }

    pub fn clear(&mut self) {
        self.frames.clear();
        self.peaks.clear();
        self.first = 0;
    }

    pub fn sample(&self, index: usize, channel: usize) -> f32 {
        self.frames[index][channel]
    }

    pub fn append(&mut self, left: &[f32], right: &[f32], capacity: usize) {
        for (&l, &r) in left.iter().zip(right) {
            let frame = [l, r];
            if (self.first + self.frames.len()) % BLOCK_SAMPLES == 0 {
                self.peaks.push_back(Peaks::new(frame));
            } else if let Some(peaks) = self.peaks.back_mut() {
                peaks.include(frame);
            }
            self.frames.push_back(frame);
        }

        let discard = self.frames.len().saturating_sub(capacity);
        self.frames.drain(..discard);
        let old_block = self.first / BLOCK_SAMPLES;
        self.first += discard;
        self.peaks.drain(..self.first / BLOCK_SAMPLES - old_block);
    }

    pub fn range_peaks(&self, range: Range<usize>, channel: usize) -> (f32, f32) {
        let start = self.first + range.start;
        let end = self.first + range.end;
        let first_full_block = start.div_ceil(BLOCK_SAMPLES);
        let block_end = end / BLOCK_SAMPLES;
        let mut min = f32::INFINITY;
        let mut max = f32::NEG_INFINITY;

        // Only use summaries for blocks completely inside the requested interval.
        let head_end = (first_full_block * BLOCK_SAMPLES).min(end);
        let tail_start = (block_end * BLOCK_SAMPLES).max(head_end);
        for absolute in (start..head_end).chain(tail_start..end) {
            let sample = self.sample(absolute - self.first, channel);
            min = min.min(sample);
            max = max.max(sample);
        }
        let oldest = self.first / BLOCK_SAMPLES;
        for block in first_full_block..block_end {
            let peaks = self.peaks[block - oldest];
            min = min.min(peaks.low[channel]);
            max = max.max(peaks.high[channel]);
        }
        (min, max)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn block_peaks_match_raw_samples_after_history_wraps() {
        let mut waveform = Waveform::default();
        for offset in 0..8 {
            let left: Vec<_> = (0..91)
                .map(|i| ((i * 13 + offset * 23) % 97) as f32)
                .collect();
            let right: Vec<_> = left.iter().map(|sample| -sample).collect();
            waveform.append(&left, &right, 305);
        }

        for channel in 0..2 {
            for range in [0..1, 0..305, 0..35, 7..265, 70..262, 200..305] {
                let (min, max) = range
                    .clone()
                    .map(|i| waveform.sample(i, channel))
                    .fold((f32::INFINITY, f32::NEG_INFINITY), |(min, max), value| {
                        (min.min(value), max.max(value))
                    });
                assert_eq!(waveform.range_peaks(range, channel), (min, max));
            }
        }
        waveform.clear();
        waveform.append(&[0.2; 128], &[-0.3; 128], 305);
        assert_eq!(waveform.range_peaks(0..128, 1), (-0.3, -0.3));
    }
}
