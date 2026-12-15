# Installation

## Homebrew

```sh
brew tap aroum/audiotop
brew install aroum/audiotop/audiotop
```

If Homebrew asks you to trust the formula, run `brew trust --formula aroum/audiotop/audiotop` and retry the install.

Run `brew upgrade audiotop` to install a newer release.

## Prebuilt Binaries

Download the appropriate archive from [GitHub Releases](https://github.com/aroum/audiotop/releases).

| Platform | Archive |
| --- | --- |
| macOS Apple Silicon | `audiotop-aarch64-apple-darwin.tar.gz` |
| macOS Intel | `audiotop-x86_64-apple-darwin.tar.gz` |
| Linux ARM64 | `audiotop-aarch64-unknown-linux-gnu.tar.gz` |
| Linux x86-64 | `audiotop-x86_64-unknown-linux-gnu.tar.gz` |
| Windows x86-64 | `audiotop-x86_64-pc-windows-msvc.zip` |

Linux systems need the ALSA runtime library. Extract `audiotop` (`audiotop.exe` on Windows) and place it somewhere in your `PATH`.

## Building from Source

### Prerequisites

- **Rust toolchain** (current stable, via [rustup](https://rustup.rs/))
- **Platform audio development headers** (for `cpal`):
  - **macOS**: Xcode Command Line Tools (`xcode-select --install`). Uses CoreAudio.
  - **Linux**: ALSA development headers (e.g., `libasound2-dev` on Debian/Ubuntu, `alsa-lib-devel` on Fedora).
  - **Windows**: MSVC build tools. Uses WASAPI.

### Build and Install

```bash
git clone https://github.com/aroum/audiotop.git
cd audiotop
cargo install --locked --path .
```

Or build a release binary without installing globally:

```bash
cargo build --locked --release
./target/release/audiotop
```

## Verify Installation

```bash
audiotop --version
audiotop --list-devices
```
