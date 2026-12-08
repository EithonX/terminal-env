use std::env;
use std::fs;
use std::io::{self, IsTerminal, Write};
use std::sync::atomic::{AtomicUsize, Ordering};

use serde::Deserialize;

use crate::paths::VelmPaths;

pub const BRAND: &str = "velm";

static DETECTED_WIDTH: AtomicUsize = AtomicUsize::new(0);

pub fn set_detected_width(cols: usize) {
    if cols > 0 {
        DETECTED_WIDTH.store(cols, Ordering::Relaxed);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputFormat {
    Human,
    Plain,
    Json,
}

impl OutputFormat {
    pub fn parse(value: &str) -> Result<Self, String> {
        match value.to_ascii_lowercase().as_str() {
            "human" => Ok(Self::Human),
            "plain" => Ok(Self::Plain),
            "json" => Ok(Self::Json),
            other => Err(format!("Invalid format: {other}")),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorMode {
    Auto,
    Always,
    Never,
}

impl ColorMode {
    pub fn parse(value: &str) -> Result<Self, String> {
        match value.to_ascii_lowercase().as_str() {
            "auto" => Ok(Self::Auto),
            "always" => Ok(Self::Always),
            "never" => Ok(Self::Never),
            other => Err(format!("Invalid color mode: {other}")),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Title,
    Text,
    Soft,
    Muted,
    Accent,
    Warning,
    Danger,
    Success,
}

#[derive(Debug, Clone, Copy)]
pub struct Glyphs {
    pub ok: &'static str,
    pub warn: &'static str,
    pub fail: &'static str,
    pub inactive: &'static str,
    pub arrow: &'static str,
}

impl Glyphs {
    pub fn detect() -> Self {
        let ascii = env::var("VELM_ASCII").ok().as_deref() == Some("1")
            || env::var("TERM").ok().as_deref() == Some("dumb");
        if ascii {
            Self {
                ok: "*",
                warn: "!",
                fail: "x",
                inactive: "-",
                arrow: "->",
            }
        } else {
            Self {
                ok: "●",
                warn: "▲",
                fail: "✕",
                inactive: "○",
                arrow: "→",
            }
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
struct ThemeFile {
    text: Option<String>,
    soft: Option<String>,
    muted: Option<String>,
    accent: Option<String>,
    warning: Option<String>,
    danger: Option<String>,
    success: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Palette {
    pub text: (u8, u8, u8),
    pub soft: (u8, u8, u8),
    pub muted: (u8, u8, u8),
    pub accent: (u8, u8, u8),
    pub warning: (u8, u8, u8),
    pub danger: (u8, u8, u8),
    pub success: (u8, u8, u8),
}

impl Default for Palette {
    fn default() -> Self {
        Self {
            text: (0xE6, 0xEB, 0xF0),
            soft: (0xA2, 0xAC, 0xB7),
            muted: (0x70, 0x7C, 0x88),
            accent: (0x7C, 0xC4, 0xE4),
            warning: (0xD6, 0xA8, 0x5F),
            danger: (0xE0, 0x78, 0x80),
            success: (0x8B, 0xB5, 0x94),
        }
    }
}

impl Palette {
    pub fn load(paths: &VelmPaths) -> Self {
        let mut pal = Self::default();
        let file = paths.velm_config().join("theme.json");
        let Ok(raw) = fs::read_to_string(file) else {
            return pal;
        };
        let Ok(parsed) = serde_json::from_str::<ThemeFile>(&raw) else {
            return pal;
        };
        if let Some(rgb) = parsed.text.as_deref().and_then(parse_hex_rgb) {
            pal.text = rgb;
        }
        if let Some(rgb) = parsed.soft.as_deref().and_then(parse_hex_rgb) {
            pal.soft = rgb;
        }
        if let Some(rgb) = parsed.muted.as_deref().and_then(parse_hex_rgb) {
            pal.muted = rgb;
        }
        if let Some(rgb) = parsed.accent.as_deref().and_then(parse_hex_rgb) {
            pal.accent = rgb;
        }
        if let Some(rgb) = parsed.warning.as_deref().and_then(parse_hex_rgb) {
            pal.warning = rgb;
        }
        if let Some(rgb) = parsed.danger.as_deref().and_then(parse_hex_rgb) {
            pal.danger = rgb;
        }
        if let Some(rgb) = parsed.success.as_deref().and_then(parse_hex_rgb) {
            pal.success = rgb;
        }
        pal
    }
}

pub fn parse_hex_rgb(hex: &str) -> Option<(u8, u8, u8)> {
    let h = hex.strip_prefix('#').unwrap_or(hex);
    if h.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&h[0..2], 16).ok()?;
    let g = u8::from_str_radix(&h[2..4], 16).ok()?;
    let b = u8::from_str_radix(&h[4..6], 16).ok()?;
    Some((r, g, b))
}

pub fn clean_text(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\x1b' {
            match chars.peek().copied() {
                Some('[') => {
                    chars.next();
                    for c in chars.by_ref() {
                        if ('@'..='~').contains(&c) {
                            break;
                        }
                    }
                }
                Some(']') => {
                    chars.next();
                    while let Some(c) = chars.next() {
                        if c == '\x07' {
                            break;
                        }
                        if c == '\x1b' && chars.peek() == Some(&'\\') {
                            chars.next();
                            break;
                        }
                    }
                }
                _ => out.push(' '),
            }
        } else if ch.is_control() {
            out.push(' ');
        } else {
            out.push(ch);
        }
    }
    out
}

pub fn display_safe(input: &str) -> String {
    input
        .chars()
        .map(|c| if c.is_control() { '?' } else { c })
        .collect()
}

pub struct Renderer {
    pub use_ansi: bool,
    pub width: usize,
    pub palette: Palette,
    pub glyphs: Glyphs,
}

impl Renderer {
    pub fn new(format: OutputFormat, color: ColorMode, paths: &VelmPaths) -> Self {
        let is_tty = io::stdout().is_terminal();
        Self::with_tty(format, color, is_tty, Palette::load(paths))
    }

    pub fn with_tty(
        format: OutputFormat,
        color: ColorMode,
        is_tty: bool,
        palette: Palette,
    ) -> Self {
        let no_color = env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty());
        let dumb = env::var("TERM").ok().as_deref() == Some("dumb");
        let use_ansi = format == OutputFormat::Human
            && match color {
                ColorMode::Always => true,
                ColorMode::Never => false,
                ColorMode::Auto => is_tty && !no_color && !dumb,
            };
        let width = env::var("COLUMNS")
            .ok()
            .and_then(|v| v.parse::<usize>().ok())
            .filter(|&w| w > 0)
            .or_else(|| {
                let detected = DETECTED_WIDTH.load(Ordering::Relaxed);
                (detected > 0).then_some(detected)
            })
            .unwrap_or(80);
        Self {
            use_ansi,
            width,
            palette,
            glyphs: Glyphs::detect(),
        }
    }

    pub fn style(&self, tone: Tone, text: &str) -> String {
        let clean = clean_text(text);
        if !self.use_ansi {
            return clean;
        }
        match tone {
            Tone::Title => format!("\x1b[1m{clean}\x1b[0m"),
            Tone::Text => Self::rgb_wrap(self.palette.text, &clean),
            Tone::Soft => Self::rgb_wrap(self.palette.soft, &clean),
            Tone::Muted => Self::rgb_wrap(self.palette.muted, &clean),
            Tone::Accent => Self::rgb_wrap(self.palette.accent, &clean),
            Tone::Warning => Self::rgb_wrap(self.palette.warning, &clean),
            Tone::Danger => Self::rgb_wrap(self.palette.danger, &clean),
            Tone::Success => Self::rgb_wrap(self.palette.success, &clean),
        }
    }

    fn rgb_wrap((r, g, b): (u8, u8, u8), text: &str) -> String {
        format!("\x1b[38;2;{r};{g};{b}m{text}\x1b[0m")
    }

    pub fn title(&self, out: &mut impl Write, command: &str) -> io::Result<()> {
        writeln!(
            out,
            "{}",
            self.style(Tone::Title, &format!("{BRAND} · {command}"))
        )
    }

    pub fn meta(&self, out: &mut impl Write, text: &str) -> io::Result<()> {
        writeln!(out, "{}", self.style(Tone::Muted, text))
    }

    pub fn section(&self, out: &mut impl Write, name: &str) -> io::Result<()> {
        writeln!(out)?;
        writeln!(out, "{}", self.style(Tone::Title, name))
    }

    pub fn row(
        &self,
        out: &mut impl Write,
        label: &str,
        value: &str,
        tone: Tone,
    ) -> io::Result<()> {
        if self.width < 72 {
            writeln!(out, "  {}", self.style(Tone::Soft, label))?;
            writeln!(out, "    {}", self.style(tone, value))
        } else {
            let col_w = if self.width >= 100 { 20 } else { 16 };
            let padded = format!("{label:<col_w$}");
            writeln!(
                out,
                "  {}  {}",
                self.style(Tone::Soft, &padded),
                self.style(tone, value)
            )
        }
    }

    pub fn attention(
        &self,
        out: &mut impl Write,
        is_failure: bool,
        label: &str,
        message: &str,
    ) -> io::Result<()> {
        let (word, tone) = if is_failure {
            ("failure", Tone::Danger)
        } else {
            ("warning", Tone::Warning)
        };
        let msg = clean_text(message);
        if self.width < 72 {
            writeln!(out, "  {}", self.style(Tone::Soft, label))?;
            writeln!(out, "    {} · {msg}", self.style(tone, word))
        } else {
            let col_w = if self.width >= 100 { 20 } else { 16 };
            let padded = format!("{label:<col_w$}");
            writeln!(
                out,
                "  {}  {} · {msg}",
                self.style(Tone::Soft, &padded),
                self.style(tone, word)
            )
        }
    }

    pub fn outcome(&self, out: &mut impl Write, tone: Tone, text: &str) -> io::Result<()> {
        writeln!(out)?;
        writeln!(out, "{}", self.style(tone, text))
    }

    pub fn hint(&self, out: &mut impl Write, text: &str) -> io::Result<()> {
        writeln!(
            out,
            "{}",
            self.style(Tone::Muted, &format!("{} {text}", self.glyphs.arrow))
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_text_strips_csi_osc_and_controls() {
        assert_eq!(clean_text("ok\x1b[31m red\x1b[0m\nnext"), "ok red next");
        assert_eq!(clean_text("a\x1b]0;title\x07b"), "ab");
    }

    #[test]
    fn row_layout_matches_width_breakpoints() {
        let mut r = Renderer::with_tty(
            OutputFormat::Human,
            ColorMode::Never,
            false,
            Palette::default(),
        );
        r.width = 50;
        let mut buf = Vec::new();
        r.row(&mut buf, "PowerShell", "7.6.6", Tone::Text).unwrap();
        assert_eq!(String::from_utf8(buf).unwrap(), "  PowerShell\n    7.6.6\n");

        r.width = 80;
        let mut buf = Vec::new();
        r.row(&mut buf, "PowerShell", "7.6.6", Tone::Text).unwrap();
        assert_eq!(
            String::from_utf8(buf).unwrap(),
            "  PowerShell        7.6.6\n"
        );

        r.width = 120;
        let mut buf = Vec::new();
        r.row(&mut buf, "PowerShell", "7.6.6", Tone::Text).unwrap();
        assert_eq!(
            String::from_utf8(buf).unwrap(),
            "  PowerShell            7.6.6\n"
        );
    }

    #[test]
    fn plain_never_emits_ansi_even_with_color_always() {
        let r = Renderer::with_tty(
            OutputFormat::Plain,
            ColorMode::Always,
            true,
            Palette::default(),
        );
        assert_eq!(r.style(Tone::Warning, "warning"), "warning");
    }
}
