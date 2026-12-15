use std::{fs, path::Path};

use anyhow::{Context, Result};
use ratatui::style::{Color, Modifier, Style};
use serde::{Deserialize, Serialize};

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ColorTheme {
    #[serde(alias = "TerminalColor")]
    Terminal,
    TerminalMono,
    Inferno,
    Viridis,
    Gruvbox,
    Cyberpunk,
    Turbo,
    Monochrome,
    MonochromeLight,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ThemeSelection {
    Builtin(ColorTheme),
    External(String),
}

pub enum Theme {
    Builtin(ColorTheme),
    External(ExternalTheme),
}

pub struct ExternalTheme {
    id: String,
    name: String,
    ui: UiColors,
    stops: Vec<(f32, (u8, u8, u8))>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ThemeFile {
    name: Option<String>,
    ui: UiFile,
    spectrum: SpectrumFile,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SpectrumFile {
    colors: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UiFile {
    background: UiColor,
    foreground: UiColor,
    muted: UiColor,
    grid: UiColor,
    accent: UiColor,
    secondary: UiColor,
    warning: UiColor,
    selected_fg: UiColor,
    selected_bg: UiColor,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum UiColor {
    Ansi(u8),
    Hex(String),
}

impl UiColor {
    fn resolve(&self) -> Result<Color> {
        match self {
            Self::Ansi(index) => {
                anyhow::ensure!(
                    *index < 16,
                    "ANSI color must be between 0 and 15, got {index}"
                );
                Ok(Color::Indexed(*index))
            }
            Self::Hex(value) => {
                let (r, g, b) = rgb(value)?;
                Ok(Color::Rgb(r, g, b))
            }
        }
    }
}

fn rgb(value: &str) -> Result<(u8, u8, u8)> {
    let hex = value
        .strip_prefix('#')
        .filter(|hex| hex.len() == 6 && hex.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .with_context(|| format!("Expected #RRGGBB, got {value:?}"))?;
    let value = u32::from_str_radix(hex, 16)?;
    Ok(((value >> 16) as u8, (value >> 8) as u8, value as u8))
}

impl UiFile {
    fn palette(self) -> Result<UiColors> {
        Ok(UiColors {
            background: self.background.resolve().context("ui.background")?,
            foreground: self.foreground.resolve().context("ui.foreground")?,
            muted: self.muted.resolve().context("ui.muted")?,
            grid: self.grid.resolve().context("ui.grid")?,
            accent: self.accent.resolve().context("ui.accent")?,
            secondary: self.secondary.resolve().context("ui.secondary")?,
            warning: self.warning.resolve().context("ui.warning")?,
            selected: Style::default()
                .fg(self.selected_fg.resolve().context("ui.selected_fg")?)
                .bg(self.selected_bg.resolve().context("ui.selected_bg")?)
                .add_modifier(Modifier::BOLD),
        })
    }
}

impl ExternalTheme {
    fn load(path: &Path) -> Result<Self> {
        let stem = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .context("Theme filename must be valid UTF-8")?;
        let source = fs::read_to_string(path)?;
        let file: ThemeFile = toml::from_str(&source)?;
        anyhow::ensure!(
            file.spectrum.colors.len() >= 2,
            "A theme needs at least two colors"
        );
        let name = file.name.as_deref().unwrap_or(stem).trim();
        anyhow::ensure!(
            !name.is_empty() && !name.chars().any(char::is_control),
            "Invalid theme name"
        );
        let last = (file.spectrum.colors.len() - 1) as f32;
        let mut stops = Vec::with_capacity(file.spectrum.colors.len());
        for (index, color) in file.spectrum.colors.iter().enumerate() {
            stops.push((index as f32 / last, rgb(color)?));
        }
        Ok(Self {
            id: format!("external:{stem}"),
            name: name.to_string(),
            ui: file.ui.palette()?,
            stops,
        })
    }
}

impl Theme {
    pub fn load_all(directory: Option<&Path>) -> Vec<Self> {
        let mut themes: Vec<_> = ColorTheme::ALL.into_iter().map(Self::Builtin).collect();
        let Some(directory) = directory else {
            return themes;
        };
        let entries = match fs::create_dir_all(directory).and_then(|_| fs::read_dir(directory)) {
            Ok(entries) => entries,
            Err(err) => {
                eprintln!("Could not read themes from {}: {err}", directory.display());
                return themes;
            }
        };
        let mut paths: Vec<_> = entries
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "toml"))
            .collect();
        paths.sort();
        for path in paths {
            match ExternalTheme::load(&path) {
                Ok(theme) => themes.push(Self::External(theme)),
                Err(err) => eprintln!("Could not load theme {}: {err:#}", path.display()),
            }
        }
        themes
    }

    pub fn name(&self) -> &str {
        match self {
            Self::Builtin(theme) => theme.name(),
            Self::External(theme) => &theme.name,
        }
    }

    pub fn selection(&self) -> ThemeSelection {
        match self {
            Self::Builtin(theme) => ThemeSelection::Builtin(*theme),
            Self::External(theme) => ThemeSelection::External(theme.id.clone()),
        }
    }

    pub fn is_terminal_mono(&self) -> bool {
        matches!(self, Self::Builtin(ColorTheme::TerminalMono))
    }

    pub fn build_lut(&self) -> [Color; 256] {
        match self {
            Self::Builtin(theme) => theme.build_lut(),
            Self::External(theme) => {
                std::array::from_fn(|i| interpolate_stops(&theme.stops, i as f32 / 255.0))
            }
        }
    }

    pub fn ui_colors(&self) -> UiColors {
        match self {
            Self::Builtin(theme) => theme.ui_colors(),
            Self::External(theme) => theme.ui,
        }
    }

    pub fn waterfall_color(&self, color: Color, depth: f32) -> Color {
        match self {
            Self::Builtin(theme) => theme.waterfall_color(color, depth),
            Self::External(theme) => mix_rgb(theme.ui.background, color, 0.35 + 0.65 * depth),
        }
    }
}

#[derive(Clone, Copy)]
pub struct UiColors {
    pub background: Color,
    pub foreground: Color,
    pub muted: Color,
    pub grid: Color,
    pub accent: Color,
    pub secondary: Color,
    pub warning: Color,
    pub selected: Style,
}

fn mix_rgb(a: Color, b: Color, amount: f32) -> Color {
    let (Color::Rgb(ar, ag, ab), Color::Rgb(br, bg, bb)) = (a, b) else {
        return a;
    };
    let mix = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * amount).round() as u8;
    Color::Rgb(mix(ar, br), mix(ag, bg), mix(ab, bb))
}

impl ColorTheme {
    pub const ALL: [ColorTheme; 9] = [
        ColorTheme::Terminal,
        ColorTheme::TerminalMono,
        ColorTheme::Inferno,
        ColorTheme::Viridis,
        ColorTheme::Gruvbox,
        ColorTheme::Cyberpunk,
        ColorTheme::Turbo,
        ColorTheme::Monochrome,
        ColorTheme::MonochromeLight,
    ];

    pub fn name(&self) -> &'static str {
        match self {
            ColorTheme::Terminal => "Terminal Color",
            ColorTheme::TerminalMono => "Terminal Mono",
            ColorTheme::Inferno => "Inferno",
            ColorTheme::Viridis => "Viridis",
            ColorTheme::Gruvbox => "Gruvbox",
            ColorTheme::Cyberpunk => "Cyberpunk",
            ColorTheme::Turbo => "Turbo",
            ColorTheme::Monochrome => "Mono (dark bg)",
            ColorTheme::MonochromeLight => "Mono (light bg)",
        }
    }

    /// Map normalized value [0.0, 1.0] to a smoothly interpolated Color
    pub fn map_color(&self, t: f32) -> Color {
        let t = t.clamp(0.0, 1.0);

        match self {
            ColorTheme::Terminal => {
                // Smooth ANSI-style gradient (DarkGray -> Blue -> Cyan -> Green -> Yellow -> Red)
                let stops = [
                    (0.00, (40, 40, 45)),
                    (0.20, (30, 80, 180)),
                    (0.40, (0, 180, 200)),
                    (0.65, (40, 190, 60)),
                    (0.85, (230, 200, 30)),
                    (1.00, (230, 50, 40)),
                ];
                interpolate_stops(&stops, t)
            }
            ColorTheme::TerminalMono => Color::Reset,
            ColorTheme::Inferno => {
                let stops = [
                    (0.00, (0, 0, 4)),
                    (0.20, (40, 11, 84)),
                    (0.40, (101, 21, 110)),
                    (0.60, (159, 42, 99)),
                    (0.80, (212, 72, 66)),
                    (0.92, (245, 125, 21)),
                    (1.00, (252, 255, 164)),
                ];
                interpolate_stops(&stops, t)
            }
            ColorTheme::Viridis => {
                let stops = [
                    (0.00, (68, 1, 84)),
                    (0.25, (59, 82, 139)),
                    (0.50, (33, 145, 140)),
                    (0.75, (94, 201, 98)),
                    (1.00, (253, 231, 37)),
                ];
                interpolate_stops(&stops, t)
            }
            ColorTheme::Gruvbox => {
                let stops = [
                    (0.00, (40, 40, 40)),
                    (0.25, (69, 133, 136)), // Blue
                    (0.50, (184, 187, 38)), // Green
                    (0.75, (250, 189, 47)), // Yellow
                    (1.00, (251, 73, 52)),  // Red
                ];
                interpolate_stops(&stops, t)
            }
            ColorTheme::Cyberpunk => {
                let stops = [
                    (0.00, (15, 5, 29)),
                    (0.35, (5, 217, 232)),  // Neon Cyan
                    (0.70, (255, 42, 109)), // Neon Pink
                    (1.00, (255, 240, 0)),  // Neon Yellow
                ];
                interpolate_stops(&stops, t)
            }
            ColorTheme::Turbo => {
                let stops = [
                    (0.00, (48, 18, 59)),
                    (0.25, (70, 134, 251)),
                    (0.50, (27, 229, 181)),
                    (0.75, (251, 185, 56)),
                    (1.00, (224, 38, 22)),
                ];
                interpolate_stops(&stops, t)
            }
            ColorTheme::Monochrome | ColorTheme::MonochromeLight => {
                let light = (144.0 + t * 111.0).round() as u8;
                let v = if *self == ColorTheme::MonochromeLight {
                    255 - light
                } else {
                    light
                };
                Color::Rgb(v, v, v)
            }
        }
    }

    pub fn ui_colors(self) -> UiColors {
        use Color::*;
        let (background, foreground, accent, secondary, warning) = match self {
            Self::Terminal => (Rgb(24, 24, 24), White, Yellow, Cyan, LightRed),
            Self::TerminalMono => (Rgb(24, 24, 24), White, White, Gray, White),
            Self::Inferno => (Rgb(16, 10, 22), White, LightYellow, LightMagenta, LightRed),
            Self::Viridis => (Rgb(17, 24, 28), White, LightYellow, LightGreen, LightCyan),
            Self::Gruvbox => (Rgb(40, 40, 40), White, Yellow, LightGreen, LightRed),
            Self::Cyberpunk => (Rgb(15, 5, 29), White, LightMagenta, LightCyan, LightYellow),
            Self::Turbo => (Rgb(24, 16, 39), White, LightYellow, LightCyan, LightRed),
            Self::Monochrome => (Rgb(24, 24, 24), White, White, Gray, White),
            Self::MonochromeLight => (Rgb(236, 236, 236), Black, Black, DarkGray, Black),
        };
        let light = self == Self::MonochromeLight;
        UiColors {
            background,
            foreground,
            accent,
            secondary,
            warning,
            muted: if light { DarkGray } else { Gray },
            grid: if light { Gray } else { DarkGray },
            selected: Style::default()
                .fg(if light { White } else { Black })
                .bg(accent)
                .add_modifier(Modifier::BOLD),
        }
    }

    pub fn waterfall_color(self, color: Color, depth: f32) -> Color {
        let Color::Rgb(r, g, b) = color else {
            return color;
        };
        let (background, fade) = match self {
            ColorTheme::Monochrome => (0.0, 0.75 + 0.25 * depth),
            ColorTheme::MonochromeLight => (255.0, 0.75 + 0.25 * depth),
            _ => (0.0, 0.35 + 0.65 * depth),
        };
        let shade = |v| (background + (f32::from(v) - background) * fade) as u8;
        Color::Rgb(shade(r), shade(g), shade(b))
    }

    /// Precalculate 256-color gradient lookup table for fast O(1) rendering
    pub fn build_lut(&self) -> [Color; 256] {
        let mut lut = [Color::Reset; 256];
        for (i, item) in lut.iter_mut().enumerate() {
            let t = i as f32 / 255.0;
            *item = self.map_color(t);
        }
        lut
    }
}

fn interpolate_stops(stops: &[(f32, (u8, u8, u8))], t: f32) -> Color {
    if t <= stops[0].0 {
        let c = stops[0].1;
        return Color::Rgb(c.0, c.1, c.2);
    }
    let last = stops.len() - 1;
    if t >= stops[last].0 {
        let c = stops[last].1;
        return Color::Rgb(c.0, c.1, c.2);
    }

    for i in 0..last {
        let (t0, c0) = stops[i];
        let (t1, c1) = stops[i + 1];
        if t >= t0 && t <= t1 {
            let frac = if t1 > t0 { (t - t0) / (t1 - t0) } else { 0.0 };
            let r = (c0.0 as f32 + frac * (c1.0 as f32 - c0.0 as f32)).round() as u8;
            let g = (c0.1 as f32 + frac * (c1.1 as f32 - c0.1 as f32)).round() as u8;
            let b = (c0.2 as f32 + frac * (c1.2 as f32 - c0.2 as f32)).round() as u8;
            return Color::Rgb(r, g, b);
        }
    }

    let c = stops[last].1;
    Color::Rgb(c.0, c.1, c.2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_color_theme_terminal_mono() {
        let theme = ColorTheme::TerminalMono;
        assert_eq!(theme.name(), "Terminal Mono");
        assert_eq!(theme.map_color(0.0), Color::Reset);
        assert_eq!(theme.map_color(0.5), Color::Reset);
        assert_eq!(theme.map_color(1.0), Color::Reset);
    }

    #[test]
    fn monochrome_palettes_invert_for_light_backgrounds() {
        let dark = ColorTheme::Monochrome;
        let light = ColorTheme::MonochromeLight;
        assert_eq!(dark.map_color(0.0), Color::Rgb(144, 144, 144));
        assert_eq!(dark.map_color(1.0), Color::Rgb(255, 255, 255));
        assert_eq!(light.map_color(0.0), Color::Rgb(111, 111, 111));
        assert_eq!(light.map_color(1.0), Color::Rgb(0, 0, 0));
        assert_eq!(
            light.waterfall_color(light.map_color(0.0), 0.0),
            Color::Rgb(147, 147, 147)
        );
        assert_eq!(dark.ui_colors().accent, Color::White);
        assert_eq!(light.ui_colors().accent, Color::Black);
    }

    #[test]
    fn external_toml_themes_load_after_builtins_and_ignore_invalid_files() {
        let dir = std::env::temp_dir().join(format!("audiotop-theme-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let ui = r##"
[ui]
background = "#102030"
foreground = "#aBcDeF"
muted = "#234567"
grid = "#345678"
accent = "#456789"
secondary = "#56789a"
warning = "#6789ab"
selected_fg = "#789abc"
selected_bg = "#89abcd"
"##;
        fs::write(
            dir.join("zeta.toml"),
            format!(
                r##"name = "Night"
[spectrum]
colors = ["#101020", "#44DDCC"]
{ui}"##
            ),
        )
        .unwrap();
        fs::write(
            dir.join("alpha.toml"),
            format!(
                r##"[spectrum]
colors = ["#ffffff", "#000000"]
{}"##,
                ui.replace(r##"background = "#102030""##, "background = 0")
                    .replace(r##"accent = "#456789""##, "accent = 14")
            ),
        )
        .unwrap();
        fs::write(dir.join("broken.toml"), r##"colors = ["#nope"]"##).unwrap();
        let themes = Theme::load_all(Some(&dir));
        let builtins = ColorTheme::ALL.len();
        assert_eq!(themes.len(), builtins + 2);
        assert_eq!(
            themes[0].selection(),
            ThemeSelection::Builtin(ColorTheme::Terminal)
        );
        assert_eq!(themes[builtins].name(), "alpha");
        assert_eq!(
            themes[builtins + 1].selection(),
            ThemeSelection::External("external:zeta".to_string())
        );
        assert_eq!(themes[builtins + 1].name(), "Night");
        let palette = themes[builtins + 1].ui_colors();
        assert_eq!(palette.background, Color::Rgb(16, 32, 48));
        assert_eq!(palette.foreground, Color::Rgb(171, 205, 239));
        assert_eq!(palette.muted, Color::Rgb(35, 69, 103));
        assert_eq!(palette.grid, Color::Rgb(52, 86, 120));
        assert_eq!(palette.accent, Color::Rgb(69, 103, 137));
        assert_eq!(palette.secondary, Color::Rgb(86, 120, 154));
        assert_eq!(palette.warning, Color::Rgb(103, 137, 171));
        assert_eq!(palette.selected.fg, Some(Color::Rgb(120, 154, 188)));
        assert_eq!(palette.selected.bg, Some(Color::Rgb(137, 171, 205)));
        assert!(palette.selected.add_modifier.contains(Modifier::BOLD));

        let ansi = themes[builtins].ui_colors();
        assert_eq!(ansi.background, Color::Indexed(0));
        assert_eq!(ansi.accent, Color::Indexed(14));
        assert!(UiColor::Ansi(16).resolve().is_err());
        assert!(UiColor::Hex("#12345g".into()).resolve().is_err());
        let lut = themes[builtins + 1].build_lut();
        assert_eq!(lut[0], Color::Rgb(16, 16, 32));
        assert_eq!(lut[255], Color::Rgb(68, 221, 204));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn test_color_theme_build_lut() {
        for theme in ColorTheme::ALL {
            let lut = theme.build_lut();
            assert_eq!(lut.len(), 256);
            assert_eq!(lut[0], theme.map_color(0.0));
            assert_eq!(lut[255], theme.map_color(1.0));
            // Middle value check
            assert_eq!(lut[128], theme.map_color(128.0 / 255.0));
        }
    }
}
