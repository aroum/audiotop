# `audiotop` Application Documentation

`audiotop` is a real-time terminal audio spectrum, waterfall, oscilloscope, and goniometer visualizer written in Rust using `cpal`, `rustfft`, and `ratatui`.

## Architecture Overview

The application is structured into four main layers:

- **Entry & CLI (`src/main.rs`)**: Parses command-line arguments with `clap`, initializes the audio host, loads `AppConfig`, starts the input audio stream, and runs the `ratatui` / `crossterm` terminal event loop.
- **Audio Capture (`src/audio/`)**:
  - `devices.rs`: Enumerates available audio input devices via `cpal` and resolves device names or numeric indices.
  - `stream.rs`: Opens a lock-free ring-buffered input stream (`ringbuf`), supporting channel pair selection and channel modes (`StereoSplit`, `MonoSum`, `LeftOnly`, `RightOnly`).
- **DSP Pipeline (`src/dsp/`)**:
  - `fft.rs`: Defines the FFT window functions.
  - `mod.rs`: Runs FFT analysis and combines overlapping FFT windows into fixed-duration spectrogram rows.
  - `scales.rs`: Maps FFT bins to `Linear` or `Logarithmic` frequency scales.
  - `octave.rs`: Computes fractional-octave band levels (`Whole`, `Half`, `Third`, `Sixth`).
  - `waveform.rs` & `smoothing.rs`: Maintains rolling stereo waveform buffers and temporal smoothing for spectrum/waterfall displays.
- **UI & Rendering (`src/ui/`, `src/app.rs`, `src/events.rs`)**:
  - `app.rs`: Holds application state (`App`), active view, theme LUT, trigger settings, and debounced config persistence.
  - `events.rs`: Handles keyboard and mouse input, including modal dialogs and view-specific controls.
  - `ui/views/`: Renders each visualization view using Unicode/Braille (`ui/braille.rs`) and theme palettes (`ui/theme.rs`).

## Versioning

`audiotop --version` or `audiotop -V` prints the binary version:

- **Local Git build**: short commit SHA.
- **Tagged release build (GitHub Actions)**: tag name (e.g., `v26.12.15`, following `vYY.MM.DD` CalVer). The release workflow verifies the binary version before packaging.
- **Regular GitHub Actions build**: first 12 characters of the commit SHA.
- **Source archive build (no Git metadata)**: package version from `Cargo.toml`.

## Command-Line Interface

```text
audiotop [OPTIONS]
```

| Flag | Short | Description | Default |
| :--- | :--- | :--- | :--- |
| `--device <DEVICE>` | `-d` | Audio input device name or index number | Saved `last_device_name` or system default |
| `--list-devices` | `-l` | List all available audio input devices and exit | `false` |
| `--pair <PAIR>` | `-p` | 1-based input channel pair index (`1` for 1–2, `2` for 3–4, etc.) | Saved `pair_idx` (`0` internally) |
| `--sample-rate <RATE>` | `-s` | Preferred sample rate in Hz (e.g., `44100`, `48000`) | Device default |
| `--fft-size <SIZE>` | — | FFT size (e.g., `1024`, `2048`, `4096`) | `2048` |

## Views

`audiotop` provides seven interactive views, accessible via number keys `1`–`7` or `Tab` / `Shift+Tab`:

1. **Dashboard (`1`)**: Combined overview showing multiple visualizations simultaneously.
2. **Oscilloscope (`2`)**: Time-domain stereo waveform with configurable trigger slope (`Rising` / `Falling`), trigger level, and waveform buffer size.
3. **Spectrum (`3`)**: Real-time frequency-domain magnitude plot with configurable frequency scale, FFT window, gain, and cursor readout.
4. **Octave (`4`)**: Fractional-octave band analyzer (`1/1`, `1/2`, `1/3`, `1/6` octave).
5. **Waterfall (`5`)**: 2D scrolling spectrogram with configurable history duration (`waterfall_duration_sec`).
6. **Isometric (`6`)**: 3D isometric waterfall view.
7. **Goniometer (`7`)**: Stereo vectorscope / phase correlation display.

## Controls

### Global Controls

- `1`–`7`: Switch directly to a specific view.
- `<` / `>`: Decrease or increase the FFT size from 256 to 16384 samples. The controls stop at both limits. `Shift+F` also increases the size.
- `{` / `}`: Decrease or increase spectrogram and 3D waterfall overlap through 0%, 25%, 50%, 75%, 90%, and 95%. The display scroll rate stays the same.
- `Tab` / `Shift+Tab`: Cycle forward/backward through views.
- `q` / `Esc`: Save configuration and quit.
- `Delete` / `Backspace`: Clear graph/waterfall history.
- `s` / `S` / `d`: Open the Settings & Device modal.

### Device & Settings Modal

- `Up` / `k`, `Down` / `j`: Select audio input device.
- `Left` / `h`, `Right` / `l`, or `1`–`9`: Select input channel pair.
- `m`: Cycle channel mode (`StereoSplit`, `MonoSum`, `LeftOnly`, `RightOnly`).
- `i` / `I`: Toggle spectrum interpolation.
- `c` / `C`: Cycle color theme forward/backward.
- `b` / `B`: Toggle transparent background mode.
- `Enter`: Apply changes and close modal.
- `Esc` / `s` / `d`: Cancel and close modal.

## Bottom Bar Reference

The bottom status bar displays context-sensitive controls for the active view:

| View | Settings | Clear | Pause | Gain | Axes | Mode | Cursor | Window | Block | Overlap | Freq | FFT | Time | Trigger | Level | Octave |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| 1. Dash | `[S]ettings` | `[Del] Clear` | `[Space] Pause / Start` | `[+/-] Gain` | `[A]xes` | `[M]ode` | `[C]ursor` | `[W]indow` | `[[]] Block` | `[{}] Overlap` | `[F]req` | `[<>] FFT` | `[↑↓] Time` | — | — | — |
| 2. Scope | `[S]ettings` | `[Del] Clear` | `[Space] Pause / Start` | `[+/-] Gain` | `[A]xes` | `[M]ode` | — | — | — | — | — | — | `[↑↓] Time` | `[T] Rising / Falling / Auto` | `[Shift+↑↓] lvl` | — |
| 3. Spectrum | `[S]ettings` | `[Del] Clear` | `[Space] Pause / Start` | `[+/-] Gain` | `[A]xes` | `[M]ode` | `[C]ursor` | `[W]indow` | `[[]] Block` | — | `[F]req` | `[<>] FFT` | — | — | — | — |
| 4. Octave | `[S]ettings` | `[Del] Clear` | `[Space] Pause / Start` | `[+/-] Gain` | `[A]xes` | `[M]ode` | `[C]ursor` | `[W]indow` | `[[]] Block` | — | — | `[<>] FFT` | — | — | — | `[O]ctave` |
| 5. Spectrogram | `[S]ettings` | `[Del] Clear` | `[Space] Pause / Start` | `[+/-] Gain` | `[A]xes` | `[M]ode` | `[C]ursor` | `[W]indow` | `[[]] Block` | `[{}] Overlap` | `[F]req` | `[<>] FFT` | `[↑↓] Time` | — | — | — |
| 6. Waterfall | `[S]ettings` | `[Del] Clear` | `[Space] Pause / Start` | `[+/-] Gain` | `[A]xes` | `[M]ode` | `[C]ursor` | `[W]indow` | `[[]] Block` | `[{}] Overlap` | `[F]req` | `[<>] FFT` | `[↑↓] Time` | — | — | — |
| 7. Goniometer | `[S]ettings` | `[Del] Clear` | `[Space] Pause / Start` | `[+/-] Gain` | `[A]xes` | — | — | — | — | — | — | — | — | — | — | — |

Channel mode indicators in the bottom bar: `L` (left), `R` (right), `S` (stereo), `L+R` (mono sum). When terminal width is limited, `Window`, `Cursor`, `Block`, `Overlap`, and `Octave` are abbreviated to `Win`, `Cur`, `Blk`, `Ovl`, and `Oct`.
