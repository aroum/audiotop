use crate::audio::stream::ChannelMode;
use crate::dsp::fft::FftWindow;
use crate::dsp::octave::OctaveFraction;
use crate::dsp::scales::FrequencyScale;
use crate::ui::theme::{ColorTheme, ThemeSelection};
use crate::ui::views::oscilloscope::TriggerSlope;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub theme: ThemeSelection,
    #[serde(default)]
    pub transparent: bool,
    pub freq_scale: FrequencyScale,
    pub window_type: FftWindow,
    pub gain_db: f32,
    pub show_axes: bool,
    pub pair_idx: usize,
    #[serde(default = "default_channel_mode")]
    pub channel_mode: ChannelMode,
    pub last_device_name: Option<String>,
    #[serde(default)]
    pub cursor_enabled: bool,
    #[serde(default = "default_cursor_pos")]
    pub cursor_pos: f32,
    #[serde(default = "default_waveform_size")]
    pub waveform_size: usize,
    #[serde(default = "default_waterfall_duration_sec")]
    pub waterfall_duration_sec: usize,
    #[serde(default = "default_block_size")]
    pub block_size: usize,
    pub overlap_percent: usize,
    #[serde(default = "default_octave_fraction")]
    pub octave_fraction: OctaveFraction,
    #[serde(default = "default_trigger_slope")]
    pub trigger_slope: TriggerSlope,
    #[serde(default = "default_trigger_level")]
    pub trigger_level: f32,
    #[serde(default = "default_interpolate")]
    pub interpolate: bool,
}

fn default_channel_mode() -> ChannelMode {
    ChannelMode::StereoSplit
}

fn default_cursor_pos() -> f32 {
    0.5
}

fn default_waveform_size() -> usize {
    2048
}

fn default_waterfall_duration_sec() -> usize {
    2
}

fn default_block_size() -> usize {
    1024
}

fn default_octave_fraction() -> OctaveFraction {
    OctaveFraction::Third
}

fn default_trigger_slope() -> TriggerSlope {
    TriggerSlope::Rising
}

fn default_trigger_level() -> f32 {
    0.0
}

fn default_interpolate() -> bool {
    true
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            theme: ThemeSelection::Builtin(ColorTheme::Terminal),
            transparent: false,
            freq_scale: FrequencyScale::Logarithmic,
            window_type: FftWindow::BlackmanHarris,
            gain_db: 0.0,
            show_axes: true,
            pair_idx: 0,
            channel_mode: ChannelMode::StereoSplit,
            last_device_name: None,
            cursor_enabled: false,
            cursor_pos: 0.5,
            waveform_size: 2048,
            waterfall_duration_sec: 2,
            block_size: 1024,
            overlap_percent: 0,
            octave_fraction: OctaveFraction::Third,
            trigger_slope: TriggerSlope::Rising,
            trigger_level: 0.0,
            interpolate: true,
        }
    }
}

pub fn config_dir() -> Option<PathBuf> {
    std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config").join("audiotop"))
}

impl AppConfig {
    pub fn load() -> Result<Self> {
        config_dir().map_or_else(|| Ok(Self::default()), |dir| Self::load_from(&dir))
    }

    fn load_from(dir: &Path) -> Result<Self> {
        let path = dir.join("config.toml");
        match fs::read_to_string(&path) {
            Ok(text) => toml::from_str(&text)
                .with_context(|| format!("Invalid settings in {}", path.display())),
            Err(err) if err.kind() == ErrorKind::NotFound => Ok(Self::default()),
            Err(err) => Err(err).with_context(|| format!("Could not read {}", path.display())),
        }
    }

    pub fn save(&self) {
        if let Some(dir) = config_dir() {
            if let Err(err) = self.save_to(&dir) {
                eprintln!("Could not save audiotop settings: {err:#}");
            }
        }
    }

    fn save_to(&self, dir: &Path) -> Result<()> {
        fs::create_dir_all(dir)?;
        let path = dir.join("config.toml");
        let temp = dir.join(format!(".config.{}.tmp", std::process::id()));
        let contents = toml::to_string_pretty(self)?;
        fs::write(&temp, contents)?;
        if let Err(err) = fs::rename(&temp, &path) {
            let _ = fs::remove_file(temp);
            return Err(err).with_context(|| format!("Could not replace {}", path.display()));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_toml_is_loaded_and_saved() {
        let dir = std::env::temp_dir().join(format!("audiotop-config-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let legacy = dir.join("config.json");
        fs::write(&legacy, r#"{"gain_db":24}"#).unwrap();

        let mut config = AppConfig::load_from(&dir).unwrap();
        assert_eq!(config.gain_db, AppConfig::default().gain_db);
        assert!(!dir.join("config.toml").exists());

        config.gain_db = 6.0;
        config.save_to(&dir).unwrap();
        assert_eq!(AppConfig::load_from(&dir).unwrap().gain_db, 6.0);
        assert_eq!(fs::read_to_string(&legacy).unwrap(), r#"{"gain_db":24}"#);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn toml_settings_round_trip_and_default_missing_fields() {
        let config: AppConfig = toml::from_str(
            r#"theme = "external:night"
gain_db = 12.0"#,
        )
        .unwrap();
        assert_eq!(
            config.theme,
            ThemeSelection::External("external:night".to_string())
        );
        assert_eq!(config.gain_db, 12.0);
        assert!(!config.transparent);
        let saved = toml::to_string_pretty(&config).unwrap();
        let reread: AppConfig = toml::from_str(&saved).unwrap();
        assert_eq!(reread.theme, config.theme);
        assert_eq!(reread.last_device_name, None);
        let builtin: AppConfig = toml::from_str(r#"theme = "Viridis""#).unwrap();
        assert_eq!(builtin.theme, ThemeSelection::Builtin(ColorTheme::Viridis));
    }
}
