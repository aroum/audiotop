# audiotop

> Real-time terminal audio spectrum, oscilloscope, waterfall, and goniometer visualizer built with **Rust**, **ratatui**, **cpal**, and **rustfft**.

## Install

```sh
brew tap aroum/audiotop
brew install aroum/audiotop/audiotop
```

If Homebrew asks you to trust the formula, run `brew trust --formula aroum/audiotop/audiotop` and retry the install.

Download prebuilt binaries for macOS, Linux, and Windows from [GitHub Releases](https://github.com/aroum/audiotop/releases).

## Motivation

I needed a simple, cross-platform oscilloscope and spectrum analyzer for debugging synthesizers. `audiotop` does not aim for laboratory measurement precision—it is designed for quick checks of waveform shape, frequency content, and stereo panning, and can also be used for aesthetic purposes.

## Features

- **Cross-Platform Audio Engine**: Powered by `cpal` (macOS CoreAudio, Linux ALSA/PulseAudio/PipeWire/JACK, Windows WASAPI).
- **Sub-Pixel Braille Rendering (2×4)**: High-resolution terminal output for waveforms, spectral peaks, and isometric ribbons.
- **Visualization Views**:
  - **Dashboard (`1`)**: 2×2 overview combining Oscilloscope, Spectrum, Goniometer, and 2D Spectrogram.
  - **Oscilloscope (`2`)**: Real-time waveform with edge trigger (`Rising`, `Falling`, `Auto Free`) and adjustable trigger level.
  - **Spectrum (`3`)**: FFT spectrum analyzer with peak markers, smoothing, configurable window functions, and frequency cursor.
  - **Octave (`4`)**: Fractional-octave RTA analyzer (`1/1`, `1/2`, `1/3`, `1/6`).
  - **Spectrogram (`5`)**: 2D scrolling spectrogram with dynamic color palettes and configurable history duration.
  - **Waterfall (`6`)**: 3D isometric cascade waterfall with frequency markers.
  - **Goniometer (`7`)**: Stereo vectorscope / Lissajous display with phase correlation and L/R balance meters.
- **Multi-Channel Audio Capture**:
  - Channel pair selection (`P1` 1–2, `P2` 3–4, `P3` 5–6, `P4` 7–8, etc.).
  - Channel modes: `StereoSplit`, `MonoSum`, `LeftOnly`, and `RightOnly`.
- **Customizable Themes & Transparency**: Built-in palettes, custom `.toml` themes, and optional terminal background transparency.

## Screenshots

### Dashboard

The 2×2 dashboard shows the waveform, FFT spectrum, stereo goniometer with L/R meters, and spectrogram at the same time.

![Dashboard with oscilloscope, spectrum, goniometer, and spectrogram](pics/dashboard.png)

### Spectrogram

A 10-second view of frequency over time. Color represents signal intensity, and the vertical cursor marks 832 Hz.

![Spectrogram with a 10-second history and a cursor at 832 Hz](pics/spectrogram.png)

### Octave analyzer

A real-time analyzer with 1/3-octave bands. Colored bars show band levels, and red marks indicate held peaks.

![One-third-octave analyzer with level bars and peak markers](pics/octave-rta.png)

## Documentation

- [Application Overview & Controls](docs/app.md)
- [Installation](docs/install.md)
- [Configuration (`config.toml`)](docs/config.md)
- [Themes](docs/themes.md)

## License

Licensed under the [MIT License](LICENSE).
