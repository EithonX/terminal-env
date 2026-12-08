use serde::Serialize;

use crate::ui::parse_hex_rgb;

pub fn is_valid_hex(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

fn srgb_to_linear(channel: u8) -> f64 {
    let c = f64::from(channel) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

pub fn hex_to_linear_rgb(hex: &str) -> Option<(f64, f64, f64)> {
    let (r, g, b) = parse_hex_rgb(hex)?;
    Some((srgb_to_linear(r), srgb_to_linear(g), srgb_to_linear(b)))
}

pub fn relative_luminance(hex: &str) -> Option<f64> {
    let (r, g, b) = hex_to_linear_rgb(hex)?;
    Some(0.2126 * r + 0.7152 * g + 0.0722 * b)
}

pub fn contrast_ratio(a: &str, b: &str) -> Option<f64> {
    let la = relative_luminance(a)?;
    let lb = relative_luminance(b)?;
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    Some((hi + 0.05) / (lo + 0.05))
}

/// Returns `(L, C, H_degrees)` in OKLCH space.
pub fn oklch(hex: &str) -> Option<(f64, f64, f64)> {
    let (r, g, b) = hex_to_linear_rgb(hex)?;
    let l = 0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b;
    let m = 0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b;
    let s = 0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b;
    let l_ = l.cbrt();
    let m_ = m.cbrt();
    let s_ = s.cbrt();
    let big_l = 0.2104542553 * l_ + 0.7936177850 * m_ - 0.0040720468 * s_;
    let a = 1.9779984951 * l_ - 2.4285922050 * m_ + 0.4505937099 * s_;
    let b_ = 0.0259040371 * l_ + 0.7827717662 * m_ - 0.8086757660 * s_;
    let c = a.hypot(b_);
    let h = b_.atan2(a).to_degrees().rem_euclid(360.0);
    Some((big_l, c, h))
}

pub fn hue_distance(h1: f64, h2: f64) -> f64 {
    let d = (h1 - h2).abs().rem_euclid(360.0);
    d.min(360.0 - d)
}

#[derive(Debug, Clone, Serialize)]
pub struct AuditIssue {
    pub severity: &'static str,
    pub code: &'static str,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ThemeAudit {
    pub name: String,
    pub appearance: String,
    pub ok: bool,
    pub errors: usize,
    pub warnings: usize,
    pub issues: Vec<AuditIssue>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contrast_ratio_matches_wcag_extremes() {
        let bw = contrast_ratio("#FFFFFF", "#000000").unwrap();
        assert!((bw - 21.0).abs() < 0.01);
        let same = contrast_ratio("#0A0E13", "#0A0E13").unwrap();
        assert!((same - 1.0).abs() < 0.001);
    }

    #[test]
    fn carbon_amber_accent_warning_are_separated() {
        let (_, _, h_acc) = oklch("#E6C47A").unwrap();
        let (_, _, h_warn) = oklch("#E8834A").unwrap();
        assert!(hue_distance(h_acc, h_warn) >= 28.0);
    }
}
