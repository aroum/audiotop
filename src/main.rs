mod app;
mod audio;
mod config;
mod dsp;
mod events;
mod ui;

use anyhow::{Context, Result};
use clap::Parser;
use crossterm::{
    event::{DisableMouseCapture, EnableMouseCapture},
    execute, queue,
    terminal::{
        disable_raw_mode, enable_raw_mode, BeginSynchronizedUpdate, EndSynchronizedUpdate,
        EnterAlternateScreen, LeaveAlternateScreen,
    },
};
use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;
use std::io;
use std::time::{Duration, Instant};

use crate::app::App;
use crate::audio::devices::{suppress_alsa_diagnostics, AudioDeviceManager};
use crate::audio::stream::create_input_stream;
use crate::config::AppConfig;

#[derive(Parser, Debug)]
#[command(name = "audiotop")]
#[command(author = "audiotop developers")]
#[command(version = env!("AUDIOTOP_VERSION"))]
#[command(about = "Real-time terminal audio spectrum, waterfall and goniometer visualizer", long_about = None)]
struct Cli {
    /// Audio input device name or index number
    #[arg(short, long)]
    device: Option<String>,

    /// List all available audio input devices and exit
    #[arg(short, long)]
    list_devices: bool,

    /// Specific input channel pair index (1 for 1-2, 2 for 3-4, etc.)
    #[arg(short = 'p', long)]
    pair: Option<usize>,

    /// Preferred sample rate (e.g. 44100, 48000)
    #[arg(short, long)]
    sample_rate: Option<u32>,

    /// FFT size (e.g. 1024, 2048, 4096)
    #[arg(long, default_value_t = 2048)]
    fft_size: usize,
}

fn main() -> Result<()> {
    let args = Cli::parse();
    suppress_alsa_diagnostics();
    let device_manager = AudioDeviceManager::new().context("Failed to initialize audio host")?;

    if args.list_devices {
        println!("Available Audio Input Devices:");
        let devices = device_manager.list_input_devices()?;
        for dev in devices {
            let default_str = if dev.is_default { " [DEFAULT]" } else { "" };
            println!(
                "  #{}: {} ({} input channels){}",
                dev.id, dev.name, dev.channels, default_str
            );
        }
        return Ok(());
    }

    let config = AppConfig::load()?;

    // Determine target device and pair from CLI or saved config
    let target_device_str = args
        .device
        .as_deref()
        .or(config.last_device_name.as_deref());
    let target_pair = args
        .pair
        .map(|p| p.saturating_sub(1))
        .unwrap_or(config.pair_idx);
    let target_mode = config.channel_mode;

    let (device, device_name) = device_manager.get_device(target_device_str)?;
    let stream_handle = create_input_stream(
        &device,
        device_name,
        args.sample_rate,
        target_pair,
        target_mode,
    )?;

    let mut app = App::new(
        Some(device_manager),
        stream_handle,
        args.fft_size,
        args.sample_rate,
        config,
    );

    // Setup terminal
    enable_raw_mode().context("Failed to enable terminal raw mode")?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen, EnableMouseCapture)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    // Main event loop
    let res = run_app(&mut terminal, &mut app);

    // Restore terminal
    disable_raw_mode()?;
    execute!(
        terminal.backend_mut(),
        LeaveAlternateScreen,
        DisableMouseCapture
    )?;
    terminal.show_cursor()?;

    if let Err(err) = res {
        eprintln!("audiotop runtime error: {:#}", err);
    }

    Ok(())
}

fn run_app(terminal: &mut Terminal<CrosstermBackend<io::Stdout>>, app: &mut App) -> Result<()> {
    const FRAME_INTERVAL: Duration = Duration::from_nanos(1_000_000_000 / 60);
    while !app.should_quit {
        let next_frame = Instant::now() + FRAME_INTERVAL;
        app.save_config_if_due();
        app.update();
        queue!(terminal.backend_mut(), BeginSynchronizedUpdate)?;
        let draw = terminal
            .draw(|f| ui::render_ui(f, app))
            .map(|frame| frame.area);
        let finish = execute!(terminal.backend_mut(), EndSynchronizedUpdate);
        let area = draw?;
        finish?;
        events::handle_events(app, next_frame, area)?;
    }
    Ok(())
}
