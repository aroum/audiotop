use anyhow::{Context, Result};
use cpal::traits::{DeviceTrait, StreamTrait};
use cpal::{Device, SampleFormat, Stream, StreamConfig, SupportedStreamConfig};
use ringbuf::traits::{Consumer, Producer, Split};
use ringbuf::HeapRb;
use serde::{Deserialize, Serialize};

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChannelMode {
    StereoSplit, // Left and Right displayed as dual stacked plots
    LeftOnly,    // Left channel only
    RightOnly,   // Right channel only
    MonoMix,     // (L + R) / 2
}

impl ChannelMode {
    pub fn next(&self) -> Self {
        match self {
            ChannelMode::StereoSplit => ChannelMode::LeftOnly,
            ChannelMode::LeftOnly => ChannelMode::RightOnly,
            ChannelMode::RightOnly => ChannelMode::MonoMix,
            ChannelMode::MonoMix => ChannelMode::StereoSplit,
        }
    }

    pub fn name(&self) -> &'static str {
        match self {
            ChannelMode::StereoSplit => "Stereo",
            ChannelMode::LeftOnly => "Left",
            ChannelMode::RightOnly => "Right",
            ChannelMode::MonoMix => "Mono",
        }
    }
}

pub type StereoFrame = [f32; 2];

pub struct AudioStreamHandle {
    pub device: Option<Device>,
    _stream: Option<Stream>,
    consumer: ringbuf::HeapCons<StereoFrame>,
    pub sample_rate: u32,
    pub total_channels: u16,
    selected_pair: usize, // 0 = 1-2, 1 = 3-4, 2 = 5-6, 3 = 7-8
    channel_mode: ChannelMode,
    pub device_name: String,
}

impl AudioStreamHandle {
    #[cfg(test)]
    pub(crate) fn for_test() -> Self {
        let (_, consumer) = HeapRb::<StereoFrame>::new(16).split();
        Self {
            device: None,
            _stream: None,
            consumer,
            sample_rate: 48000,
            total_channels: 4,
            selected_pair: 0,
            channel_mode: ChannelMode::StereoSplit,
            device_name: "Test input".to_string(),
        }
    }

    pub fn read_stereo_frames(&mut self, buffer: &mut [StereoFrame]) -> usize {
        self.consumer.pop_slice(buffer)
    }

    pub fn discard_pending_frames(&mut self) {
        self.consumer.clear();
    }

    pub fn get_selected_pair(&self) -> usize {
        self.selected_pair
    }

    pub fn selected_pair_has_right(&self) -> bool {
        self.selected_pair < usize::from(self.total_channels) / 2
    }

    pub fn get_channel_mode(&self) -> ChannelMode {
        self.channel_mode
    }

    pub fn set_channel_mode(&mut self, mode: ChannelMode) {
        self.channel_mode = mode;
    }
}

pub fn create_input_stream(
    device: &Device,
    device_name: String,
    sample_rate_opt: Option<u32>,
    initial_pair: usize,
    initial_mode: ChannelMode,
) -> Result<AudioStreamHandle> {
    let supported_config: SupportedStreamConfig = device
        .default_input_config()
        .context("Failed to get default input config")?;

    let sample_format = supported_config.sample_format();
    let channels = supported_config.channels();
    let sample_rate = sample_rate_opt.unwrap_or_else(|| supported_config.sample_rate().0);

    let stream_config = StreamConfig {
        channels,
        sample_rate: cpal::SampleRate(sample_rate),
        buffer_size: cpal::BufferSize::Default,
    };

    let ring_buffer = HeapRb::<StereoFrame>::new(65536 * 2);
    let (mut producer, consumer) = ring_buffer.split();
    let selected_pair = initial_pair.min(usize::from(channels).div_ceil(2).saturating_sub(1));

    let ch_count = channels as usize;

    let err_fn = |err| {
        eprintln!("Audio input stream error: {}", err);
    };

    let stream = match sample_format {
        SampleFormat::F32 => device.build_input_stream(
            &stream_config,
            move |data: &[f32], _: &cpal::InputCallbackInfo| {
                process_and_push_stereo(data, ch_count, &mut producer, selected_pair, |sample| {
                    sample
                });
            },
            err_fn,
            None,
        )?,
        SampleFormat::I16 => device.build_input_stream(
            &stream_config,
            move |data: &[i16], _: &cpal::InputCallbackInfo| {
                process_and_push_stereo(data, ch_count, &mut producer, selected_pair, |s| {
                    s as f32 / i16::MAX as f32
                });
            },
            err_fn,
            None,
        )?,
        SampleFormat::U16 => device.build_input_stream(
            &stream_config,
            move |data: &[u16], _: &cpal::InputCallbackInfo| {
                process_and_push_stereo(data, ch_count, &mut producer, selected_pair, |s| {
                    (s as f32 - 32768.0) / 32768.0
                });
            },
            err_fn,
            None,
        )?,
        _ => anyhow::bail!("Unsupported sample format: {:?}", sample_format),
    };

    stream.play().context("Failed to play input stream")?;

    Ok(AudioStreamHandle {
        device: Some(device.clone()),
        _stream: Some(stream),
        consumer,
        sample_rate,
        total_channels: channels,
        selected_pair,
        channel_mode: initial_mode,
        device_name,
    })
}

fn process_and_push_stereo<T: Copy>(
    data: &[T],
    ch_count: usize,
    producer: &mut ringbuf::HeapProd<StereoFrame>,
    pair: usize,
    convert: impl Fn(T) -> f32,
) {
    if ch_count == 0 {
        return;
    }

    let left = pair * 2;
    let right = left + 1;
    for frame in data.chunks_exact(ch_count) {
        let l = frame.get(left).copied().map(&convert).unwrap_or(0.0);
        let r = frame.get(right).copied().map(&convert).unwrap_or(l);
        if producer.try_push([l, r]).is_err() {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_process_and_push_stereo_preserves_distinct_channels() {
        let ring_buffer = HeapRb::<StereoFrame>::new(2);
        let (mut prod, mut cons) = ring_buffer.split();

        // 4 frames of 2-channel audio: L != R
        let input_data = [0.1, -0.1, 0.2, -0.2, 0.3, -0.3, 0.4, -0.4];
        process_and_push_stereo(&input_data, 2, &mut prod, 0, |sample| sample);

        assert_eq!(cons.try_pop(), Some([0.1, -0.1]));
        process_and_push_stereo(&input_data[4..], 2, &mut prod, 0, |sample| sample);
        assert_eq!(cons.try_pop(), Some([0.2, -0.2]));
        assert_eq!(cons.try_pop(), Some([0.3, -0.3]));
        assert_eq!(cons.try_pop(), None);
    }
}
