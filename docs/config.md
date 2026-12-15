# Configuration (`config.toml`)

`audiotop` stores its persistent settings in TOML format at:

```text
~/.config/audiotop/config.toml
```

If the file does not exist, `audiotop` uses built-in defaults. Settings are saved automatically when quitting (`q` / `Esc`) or after interactive changes. Missing fields in an existing `config.toml` automatically fall back to their default values (`#[serde(default)]`).

## Configuration Fields

| Key | Type | Default | Description |
| :--- | :--- | :--- | :--- |
| `theme` | String | `"Terminal"` | Active theme. Built-in name (e.g. `"Terminal"`, `"Gruvbox"`) or `"external:<filename_stem>"` for custom themes. |
| `transparent` | Boolean | `false` | When `true`, omits the theme background color so the terminal's own background shows through. |
| `freq_scale` | String | `"Logarithmic"` | Frequency axis scaling: `"Linear"` or `"Logarithmic"`. |
| `window_type` | String | `"BlackmanHarris"` | FFT window function: `"Hann"`, `"Hamming"`, `"Blackman"`, `"BlackmanHarris"`, or `"Rectangular"`. |
| `gain_db` | Float | `0.0` | Input gain offset in decibels (dB). |
| `show_axes` | Boolean | `true` | Show or hide coordinate axes and labels on plots. |
| `pair_idx` | Integer | `0` | 0-based input channel pair index (`0` = channels 1–2, `1` = channels 3–4, etc.). |
| `channel_mode` | String | `"StereoSplit"` | Channel routing mode: `"StereoSplit"`, `"MonoSum"`, `"LeftOnly"`, or `"RightOnly"`. |
| `last_device_name` | String \| null | `null` | Name of the last selected audio input device. Used on startup unless overridden by `--device`. |
| `cursor_enabled` | Boolean | `false` | Enable or disable the interactive frequency/time cursor. |
| `cursor_pos` | Float | `0.5` | Normalized cursor position (`0.0` to `1.0`). |
| `waveform_size` | Integer | `2048` | Number of samples displayed in the oscilloscope waveform buffer (clamped to `48..=1_048_576`). |
| `waterfall_duration_sec` | Integer | `2` | History duration in seconds for the 2D waterfall spectrogram. |
| `block_size` | Integer | `1024` | Audio processing block size in samples. |
| `overlap_percent` | Integer | `0` | FFT window overlap percentage (clamped to `0..=95`). Keyboard presets are 0%, 25%, 50%, 75%, 90%, and 95%. |
| `octave_fraction` | String | `"Third"` | Octave band resolution: `"Whole"`, `"Half"`, `"Third"`, or `"Sixth"`. |
| `trigger_slope` | String | `"Rising"` | Oscilloscope trigger edge: `"Rising"` or `"Falling"`. |
| `trigger_level` | Float | `0.0` | Oscilloscope trigger threshold level. |
| `interpolate` | Boolean | `true` | Enable or disable smooth interpolation between spectrum bins. |

## Example `config.toml`

```toml
theme = "Gruvbox"
transparent = false
freq_scale = "Logarithmic"
window_type = "BlackmanHarris"
gain_db = 0.0
show_axes = true
pair_idx = 0
channel_mode = "StereoSplit"
last_device_name = "MacBook Pro Microphone"
cursor_enabled = false
cursor_pos = 0.5
waveform_size = 2048
waterfall_duration_sec = 2
block_size = 1024
overlap_percent = 50
octave_fraction = "Third"
trigger_slope = "Rising"
trigger_level = 0.0
interpolate = true
```
