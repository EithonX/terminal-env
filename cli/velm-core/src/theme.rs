use std::collections::BTreeMap;
use std::env;
use std::fs::{self, OpenOptions};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};
use std::io::{self, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};

use crate::color::{
    contrast_ratio, hue_distance, is_valid_hex, oklch, relative_luminance, AuditIssue, ThemeAudit,
};
use crate::directive;
use crate::paths::{find_on_path, read_trimmed_file, VelmPaths};
use crate::ui::{clean_text, parse_hex_rgb, ColorMode, OutputFormat, Renderer, Tone};

const WT_PROFILE_GUID: &str = "{f4fcbca4-728d-4e4d-a520-45a0e623d5ff}";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PromptLayout {
    Compact,
    TwoLine,
}

impl PromptLayout {
    pub fn parse(value: &str) -> Result<Self, String> {
        match value.trim().to_ascii_lowercase().as_str() {
            "compact" | "single" | "one-line" => Ok(Self::Compact),
            "two-line" | "twoline" | "spacious" => Ok(Self::TwoLine),
            other => Err(format!(
                "Invalid prompt layout: {other} (expected compact|two-line)"
            )),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Compact => "compact",
            Self::TwoLine => "two-line",
        }
    }
}

pub fn active_prompt_layout(paths: &VelmPaths) -> PromptLayout {
    read_trimmed_file(&paths.velm_state().join("prompt-layout"))
        .and_then(|v| PromptLayout::parse(&v).ok())
        .unwrap_or(PromptLayout::Compact)
}

fn apply_omp_layout(doc: &mut serde_json::Value, layout: PromptLayout) {
    let Some(blocks) = doc.get_mut("blocks").and_then(|v| v.as_array_mut()) else {
        return;
    };
    let mut all_segments: Vec<serde_json::Value> = Vec::new();
    for blk in blocks.iter() {
        if blk.get("type").and_then(|v| v.as_str()) == Some("prompt") {
            if let Some(segs) = blk.get("segments").and_then(|v| v.as_array()) {
                all_segments.extend(segs.iter().cloned());
            }
        }
    }
    if all_segments.is_empty() {
        return;
    }

    let status_idx = all_segments
        .iter()
        .position(|s| s.get("type").and_then(|v| v.as_str()) == Some("status"));

    match layout {
        PromptLayout::Compact => {
            if let Some(idx) = status_idx {
                let has_pipe = idx > 0
                    && all_segments[idx - 1]
                        .get("template")
                        .and_then(|v| v.as_str())
                        .is_some_and(|t| t.contains('│'));
                if !has_pipe {
                    all_segments.insert(
                        idx,
                        serde_json::json!({
                            "type": "text",
                            "style": "plain",
                            "foreground": "p:muted",
                            "template": " │ "
                        }),
                    );
                }
            }
            *blocks = vec![serde_json::json!({
                "type": "prompt",
                "alignment": "left",
                "segments": all_segments
            })];
        }
        PromptLayout::TwoLine => {
            let Some(idx) = status_idx else {
                return;
            };
            let mut top: Vec<serde_json::Value> = all_segments[..idx].to_vec();
            if top
                .last()
                .and_then(|s| s.get("template"))
                .and_then(|v| v.as_str())
                .is_some_and(|t| t.contains('│'))
            {
                top.pop();
            }
            let bottom: Vec<serde_json::Value> = all_segments[idx..].to_vec();
            *blocks = vec![
                serde_json::json!({
                    "type": "prompt",
                    "alignment": "left",
                    "segments": top
                }),
                serde_json::json!({
                    "type": "prompt",
                    "alignment": "left",
                    "newline": true,
                    "segments": bottom
                }),
            ];
        }
    }
}

pub fn set_prompt_layout(paths: &VelmPaths, layout: PromptLayout) -> Result<(), String> {
    atomic_write(
        &paths.velm_state().join("prompt-layout"),
        &format!("{}\n", layout.as_str()),
    )
    .map_err(|e| e.to_string())?;
    let omp_cfg = paths.config_root.join("oh-my-posh").join("velm.omp.json");
    if omp_cfg.is_file() {
        let raw = fs::read_to_string(&omp_cfg).map_err(|e| e.to_string())?;
        let mut doc: serde_json::Value =
            serde_json::from_str(&raw).map_err(|e| format!("Invalid velm.omp.json: {e}"))?;
        apply_omp_layout(&mut doc, layout);
        let rendered = serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())?;
        atomic_write(&omp_cfg, &format!("{rendered}\n")).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn bat_config_dir(paths: &VelmPaths) -> PathBuf {
    if let Some(dir) = env::var_os("BAT_CONFIG_DIR").filter(|v| !v.is_empty()) {
        return PathBuf::from(dir);
    }
    #[cfg(windows)]
    if let Some(appdata) = env::var_os("APPDATA").filter(|v| !v.is_empty()) {
        return PathBuf::from(appdata).join("bat");
    }
    paths.config_root.join("bat")
}

fn sync_bat_tmtheme(paths: &VelmPaths, tmtheme: &str) -> bool {
    let Some(bat_bin) = find_on_path("bat") else {
        return false;
    };
    let theme_dest = bat_config_dir(paths).join("themes").join("velm.tmTheme");
    if atomic_write(&theme_dest, tmtheme).is_err() {
        return false;
    }
    Command::new(bat_bin)
        .args(["cache", "--build"])
        .output()
        .is_ok_and(|o| o.status.success())
}


#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ThemeManifest {
    pub name: String,
    pub label: String,
    pub appearance: String,
    #[serde(default)]
    pub description: String,
    pub bg: String,
    pub surface: String,
    pub surface_active: String,
    pub line: String,
    pub text: String,
    pub soft: String,
    pub muted: String,
    pub accent: String,
    pub warning: String,
    pub danger: String,
    pub success: String,
    #[serde(default)]
    pub diff_plus_bg: Option<String>,
    #[serde(default)]
    pub diff_plus_emph: Option<String>,
    #[serde(default)]
    pub diff_minus_bg: Option<String>,
    #[serde(default)]
    pub diff_minus_emph: Option<String>,
    #[serde(default)]
    pub ansi_0: Option<String>,
    #[serde(default)]
    pub ansi_1: Option<String>,
    #[serde(default)]
    pub ansi_2: Option<String>,
    #[serde(default)]
    pub ansi_3: Option<String>,
    #[serde(default)]
    pub ansi_4: Option<String>,
    #[serde(default)]
    pub ansi_5: Option<String>,
    #[serde(default)]
    pub ansi_6: Option<String>,
    #[serde(default)]
    pub ansi_7: Option<String>,
    #[serde(default)]
    pub ansi_8: Option<String>,
    #[serde(default)]
    pub ansi_9: Option<String>,
    #[serde(default)]
    pub ansi_10: Option<String>,
    #[serde(default)]
    pub ansi_11: Option<String>,
    #[serde(default)]
    pub ansi_12: Option<String>,
    #[serde(default)]
    pub ansi_13: Option<String>,
    #[serde(default)]
    pub ansi_14: Option<String>,
    #[serde(default)]
    pub ansi_15: Option<String>,
}

impl ThemeManifest {
    pub fn ansi_slots(&self) -> [Option<&str>; 16] {
        [
            self.ansi_0.as_deref(),
            self.ansi_1.as_deref(),
            self.ansi_2.as_deref(),
            self.ansi_3.as_deref(),
            self.ansi_4.as_deref(),
            self.ansi_5.as_deref(),
            self.ansi_6.as_deref(),
            self.ansi_7.as_deref(),
            self.ansi_8.as_deref(),
            self.ansi_9.as_deref(),
            self.ansi_10.as_deref(),
            self.ansi_11.as_deref(),
            self.ansi_12.as_deref(),
            self.ansi_13.as_deref(),
            self.ansi_14.as_deref(),
            self.ansi_15.as_deref(),
        ]
    }

    pub fn diff_plus_bg(&self) -> &str {
        self.diff_plus_bg.as_deref().unwrap_or(&self.surface)
    }

    pub fn diff_plus_emph(&self) -> &str {
        self.diff_plus_emph
            .as_deref()
            .unwrap_or(&self.surface_active)
    }

    pub fn diff_minus_bg(&self) -> &str {
        self.diff_minus_bg.as_deref().unwrap_or(&self.surface)
    }

    pub fn diff_minus_emph(&self) -> &str {
        self.diff_minus_emph
            .as_deref()
            .unwrap_or(&self.surface_active)
    }

    pub fn purple(&self) -> &str {
        self.ansi_5.as_deref().unwrap_or(&self.soft)
    }

    pub fn blue(&self) -> &str {
        self.ansi_4.as_deref().unwrap_or(&self.accent)
    }

    pub fn validate_required_hex(&self, path: &Path) -> Result<(), String> {
        let fields = [
            &self.bg,
            &self.surface,
            &self.surface_active,
            &self.line,
            &self.text,
            &self.soft,
            &self.muted,
            &self.accent,
            &self.warning,
            &self.danger,
            &self.success,
        ];
        if fields.iter().all(|v| is_valid_hex(v)) {
            Ok(())
        } else {
            Err(format!("Malformed theme manifest: {}", path.display()))
        }
    }
}

#[derive(Debug, Clone)]
pub struct CatalogEntry {
    pub name: String,
    pub label: String,
    pub appearance: String,
    pub description: String,
    pub local: bool,
    pub path: PathBuf,
}

#[derive(Debug, Deserialize)]
struct AppearancePrefs {
    dark: Option<String>,
    light: Option<String>,
}

pub fn is_valid_theme_name(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first.is_ascii_lowercase() || first.is_ascii_digit())
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

pub fn active_theme_name(paths: &VelmPaths) -> String {
    read_trimmed_file(&paths.velm_state().join("theme"))
        .unwrap_or_else(|| "obsidian-slate".to_string())
}

pub fn resolve_theme_file(paths: &VelmPaths, name: &str) -> Option<(PathBuf, bool)> {
    let local = paths.velm_local_themes().join(format!("{name}.json"));
    if local.is_file() {
        return Some((local, true));
    }
    let managed = paths.velm_themes().join(format!("{name}.json"));
    if managed.is_file() {
        return Some((managed, false));
    }
    None
}

pub fn load_manifest(path: &Path) -> Result<ThemeManifest, String> {
    let raw = fs::read_to_string(path)
        .map_err(|e| format!("Could not read theme {}: {e}", path.display()))?;
    serde_json::from_str(&raw)
        .map_err(|e| format!("Malformed theme manifest {}: {e}", path.display()))
}

pub fn list_catalog(paths: &VelmPaths) -> Vec<CatalogEntry> {
    let mut by_name: BTreeMap<String, CatalogEntry> = BTreeMap::new();
    for (dir, is_local) in [
        (paths.velm_themes(), false),
        (paths.velm_local_themes(), true),
    ] {
        let Ok(rd) = fs::read_dir(&dir) else {
            continue;
        };
        let mut files: Vec<PathBuf> = rd
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_file() && p.extension().is_some_and(|e| e == "json"))
            .collect();
        files.sort();
        for file in files {
            let stem = file
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            if stem.is_empty() {
                continue;
            }
            if let Ok(m) = load_manifest(&file) {
                let name = if m.name.is_empty() { stem } else { m.name };
                by_name.insert(
                    name.clone(),
                    CatalogEntry {
                        name,
                        label: m.label,
                        appearance: m.appearance,
                        description: m.description,
                        local: is_local,
                        path: file,
                    },
                );
            }
        }
    }
    by_name.into_values().collect()
}

pub fn audit_theme(manifest: &ThemeManifest) -> ThemeAudit {
    let mut issues: Vec<AuditIssue> = Vec::new();
    let appearance = manifest.appearance.as_str();
    if appearance != "dark" && appearance != "light" {
        issues.push(AuditIssue {
            severity: "error",
            code: "appearance",
            message: format!("appearance must be 'dark' or 'light' (got '{appearance}')"),
        });
    }

    let bg = manifest.bg.as_str();
    let req = [
        ("bg", manifest.bg.as_str()),
        ("surface", manifest.surface.as_str()),
        ("surface_active", manifest.surface_active.as_str()),
        ("line", manifest.line.as_str()),
        ("text", manifest.text.as_str()),
        ("soft", manifest.soft.as_str()),
        ("muted", manifest.muted.as_str()),
        ("accent", manifest.accent.as_str()),
        ("warning", manifest.warning.as_str()),
        ("danger", manifest.danger.as_str()),
        ("success", manifest.success.as_str()),
    ];
    let mut hex_ok = true;
    for (role, val) in req {
        if !is_valid_hex(val) {
            hex_ok = false;
            issues.push(AuditIssue {
                severity: "error",
                code: "hex_format",
                message: format!("{role} is not a valid #RRGGBB color: '{val}'"),
            });
        }
    }

    if hex_ok {
        if let Some(c) = contrast_ratio(&manifest.text, bg) {
            if c < 7.0 {
                issues.push(AuditIssue {
                    severity: "error",
                    code: "contrast_text",
                    message: format!("text/bg contrast {c:.2}:1 is below WCAG AAA 7.0:1"),
                });
            }
        }
        for (role, val) in [
            ("soft", manifest.soft.as_str()),
            ("accent", manifest.accent.as_str()),
            ("warning", manifest.warning.as_str()),
            ("danger", manifest.danger.as_str()),
            ("success", manifest.success.as_str()),
        ] {
            if let Some(c) = contrast_ratio(val, bg) {
                if c < 4.5 {
                    issues.push(AuditIssue {
                        severity: "error",
                        code: "contrast_role",
                        message: format!("{role}/bg contrast {c:.2}:1 is below WCAG AA 4.5:1"),
                    });
                }
            }
        }
        if let Some(c) = contrast_ratio(&manifest.muted, bg) {
            if c < 3.5 {
                issues.push(AuditIssue {
                    severity: "error",
                    code: "contrast_muted",
                    message: format!("muted/bg contrast {c:.2}:1 is below minimum 3.5:1"),
                });
            }
        }

        let chromatic = [
            ("accent", manifest.accent.as_str()),
            ("warning", manifest.warning.as_str()),
            ("danger", manifest.danger.as_str()),
            ("success", manifest.success.as_str()),
        ];
        for (i, (n1, h1_hex)) in chromatic.iter().enumerate() {
            for (n2, h2_hex) in &chromatic[i + 1..] {
                if let (Some((_, _, h1)), Some((_, _, h2))) = (oklch(h1_hex), oklch(h2_hex)) {
                    let sep = hue_distance(h1, h2);
                    if sep < 28.0 {
                        issues.push(AuditIssue {
                            severity: "error",
                            code: "hue_collision",
                            message: format!(
                                "{n1} and {n2} OKLCH hue separation is {sep:.1}° (minimum 28.0°)"
                            ),
                        });
                    }
                }
            }
        }

        let ansi = manifest.ansi_slots();
        let has_any_ansi = ansi.iter().any(Option::is_some);
        if has_any_ansi {
            for idx in [1usize, 2, 3, 4, 5, 6, 9, 10, 11, 12, 13, 14] {
                if let Some(val) = ansi[idx] {
                    if !is_valid_hex(val) {
                        issues.push(AuditIssue {
                            severity: "error",
                            code: "ansi_hex",
                            message: format!("ansi_{idx} is not a valid #RRGGBB color"),
                        });
                    } else if let Some(c) = contrast_ratio(val, bg) {
                        if c < 4.0 {
                            issues.push(AuditIssue {
                                severity: "error",
                                code: "ansi_contrast",
                                message: format!("ansi_{idx}/bg contrast {c:.2}:1 is below 4.0:1"),
                            });
                        }
                    }
                }
            }

            if let (Some(a0), Some(a7), Some(a8), Some(a15)) =
                (ansi[0], ansi[7], ansi[8], ansi[15])
            {
                if [a0, a7, a8, a15].iter().all(|v| is_valid_hex(v)) {
                    if appearance == "dark" {
                        if a0.eq_ignore_ascii_case(bg)
                            || contrast_ratio(a0, bg).unwrap_or(1.0) < 1.2
                        {
                            issues.push(AuditIssue {
                                severity: "error",
                                code: "ansi_dark_black",
                                message: "dark theme ansi_0 must be lifted above canvas bg (>= 1.2:1)".to_string(),
                            });
                        }
                        if contrast_ratio(a7, bg).unwrap_or(1.0) < 4.5
                            || contrast_ratio(a15, bg).unwrap_or(1.0) < 7.0
                        {
                            issues.push(AuditIssue {
                                severity: "error",
                                code: "ansi_dark_white",
                                message: "dark theme ansi_7/ansi_15 contrast against bg is too low".to_string(),
                            });
                        }
                        if contrast_ratio(a15, a0).unwrap_or(1.0) < 7.0 {
                            issues.push(AuditIssue {
                                severity: "error",
                                code: "ansi_badge_contrast",
                                message: "dark theme ansi_15/ansi_0 badge contrast is below 7.0:1".to_string(),
                            });
                        }
                    } else if appearance == "light" {
                        if a0.eq_ignore_ascii_case(a15) {
                            issues.push(AuditIssue {
                                severity: "error",
                                code: "ansi_light_poles",
                                message: "light theme ansi_0 and ansi_15 must not be identical".to_string(),
                            });
                        }
                        if contrast_ratio(a0, bg).unwrap_or(1.0) < 7.0
                            || contrast_ratio(a8, bg).unwrap_or(1.0) < 3.5
                        {
                            issues.push(AuditIssue {
                                severity: "error",
                                code: "ansi_light_darks",
                                message: "light theme ansi_0/ansi_8 contrast against bg is too low".to_string(),
                            });
                        }
                        if contrast_ratio(a0, a7).unwrap_or(1.0) < 7.0
                            || contrast_ratio(a0, a15).unwrap_or(1.0) < 10.0
                        {
                            issues.push(AuditIssue {
                                severity: "error",
                                code: "ansi_light_badges",
                                message: "light theme ansi_0 on ansi_7/ansi_15 badge contrast is too low".to_string(),
                            });
                        }
                        if let (Some(l0), Some(l8), Some(l7), Some(l15)) = (
                            relative_luminance(a0),
                            relative_luminance(a8),
                            relative_luminance(a7),
                            relative_luminance(a15),
                        ) {
                            if !(l15 > l7 && l7 > l8 && l8 > l0) {
                                issues.push(AuditIssue {
                                    severity: "error",
                                    code: "ansi_light_order",
                                    message: "light theme neutral luminance must satisfy ansi_15 > ansi_7 > ansi_8 > ansi_0".to_string(),
                                });
                            }
                        }
                    }
                }
            }
        }
    }

    let errors = issues.iter().filter(|i| i.severity == "error").count();
    let warnings = issues.iter().filter(|i| i.severity == "warning").count();
    ThemeAudit {
        name: manifest.name.clone(),
        appearance: manifest.appearance.clone(),
        ok: errors == 0,
        errors,
        warnings,
        issues,
    }
}

pub fn detect_os_appearance() -> &'static str {
    if let Ok(override_val) = env::var("VELM_OS_APPEARANCE") {
        let lower = override_val.trim().to_ascii_lowercase();
        if lower == "light" {
            return "light";
        }
        if lower == "dark" {
            return "dark";
        }
    }

    #[cfg(windows)]
    {
        if let Ok(out) = Command::new("reg")
            .args([
                "query",
                r"HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
                "/v",
                "AppsUseLightTheme",
            ])
            .output()
        {
            let text = String::from_utf8_lossy(&out.stdout);
            for line in text.lines() {
                if line.contains("AppsUseLightTheme") {
                    if line.trim_end().ends_with("0x1") {
                        return "light";
                    }
                    if line.trim_end().ends_with("0x0") {
                        return "dark";
                    }
                }
            }
        }
        "dark"
    }

    #[cfg(target_os = "macos")]
    {
        if let Ok(out) = Command::new("defaults")
            .args(["read", "-g", "AppleInterfaceStyle"])
            .output()
        {
            if out.status.success()
                && String::from_utf8_lossy(&out.stdout)
                    .trim()
                    .eq_ignore_ascii_case("dark")
            {
                return "dark";
            }
            return "light";
        }
        "dark"
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Ok(out) = Command::new("gsettings")
            .args(["get", "org.gnome.desktop.interface", "color-scheme"])
            .output()
        {
            if out.status.success() {
                let text = String::from_utf8_lossy(&out.stdout).to_ascii_lowercase();
                if text.contains("prefer-light") {
                    return "light";
                }
                if text.contains("prefer-dark") {
                    return "dark";
                }
            }
        }
        "dark"
    }
}

pub fn resolve_auto_theme_name(paths: &VelmPaths) -> (String, &'static str) {
    let appearance = detect_os_appearance();
    let prefs_file = paths.velm_config().join("appearance.toml");
    let prefs = fs::read_to_string(prefs_file)
        .ok()
        .and_then(|s| toml::from_str::<AppearancePrefs>(&s).ok());
    let chosen = match appearance {
        "light" => prefs
            .and_then(|p| p.light)
            .unwrap_or_else(|| "alabaster-slate".to_string()),
        _ => prefs
            .and_then(|p| p.dark)
            .unwrap_or_else(|| "obsidian-slate".to_string()),
    };
    (chosen, appearance)
}

static ATOMIC_NONCE: AtomicU64 = AtomicU64::new(0);

fn next_nonce() -> u64 {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    nanos ^ ATOMIC_NONCE.fetch_add(1, Ordering::Relaxed).wrapping_mul(0x9E37_79B9)
}

pub fn atomic_write(dest: &Path, content: &str) -> io::Result<()> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    let file_name = dest
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".to_string());
    let pid = std::process::id();

    let mut tmp = None;
    let mut file = None;
    for _ in 0..8 {
        let candidate = dest.with_file_name(format!(".{file_name}.tmp.{pid}.{:x}", next_nonce()));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(f) => {
                tmp = Some(candidate);
                file = Some(f);
                break;
            }
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(err) => return Err(err),
        }
    }
    let (tmp_path, mut tmp_file) = match (tmp, file) {
        (Some(p), Some(f)) => (p, f),
        _ => return Err(io::Error::other("could not allocate temporary file")),
    };

    if let Err(err) = tmp_file
        .write_all(content.as_bytes())
        .and_then(|()| tmp_file.sync_all())
    {
        drop(tmp_file);
        let _ = fs::remove_file(&tmp_path);
        return Err(err);
    }
    drop(tmp_file);

    match fs::rename(&tmp_path, dest) {
        Ok(()) => Ok(()),
        Err(first_err) => {
            if !dest.exists() {
                let _ = fs::remove_file(&tmp_path);
                return Err(first_err);
            }
            // Backup-aside preserves dest if the replacement rename fails on Windows.
            let backup = dest.with_file_name(format!(".{file_name}.bak.{pid}.{:x}", next_nonce()));
            if let Err(bak_err) = fs::rename(dest, &backup) {
                let _ = fs::remove_file(&tmp_path);
                return Err(bak_err);
            }
            match fs::rename(&tmp_path, dest) {
                Ok(()) => {
                    let _ = fs::remove_file(&backup);
                    Ok(())
                }
                Err(rename_err) => {
                    let _ = fs::rename(&backup, dest);
                    let _ = fs::remove_file(&tmp_path);
                    Err(rename_err)
                }
            }
        }
    }
}

fn hex_rgb_semi(hex: &str) -> String {
    let (r, g, b) = parse_hex_rgb(hex).unwrap_or((230, 235, 240));
    format!("{r};{g};{b}")
}

pub fn generate_ls_colors(t: &ThemeManifest) -> String {
    let fg_text = format!("38;2;{}", hex_rgb_semi(&t.text));
    let fg_soft = format!("38;2;{}", hex_rgb_semi(&t.soft));
    let fg_muted = format!("38;2;{}", hex_rgb_semi(&t.muted));
    let fg_accent = format!("38;2;{}", hex_rgb_semi(&t.accent));
    let fg_success = format!("38;2;{}", hex_rgb_semi(&t.success));
    let fg_warning = format!("38;2;{}", hex_rgb_semi(&t.warning));
    let fg_danger = format!("38;2;{}", hex_rgb_semi(&t.danger));
    let fg_purple = format!("38;2;{}", hex_rgb_semi(t.purple()));

    let mut pairs: Vec<String> = vec![
        "rs=0".to_string(),
        format!("no={fg_text}"),
        format!("fi={fg_text}"),
        format!("di=1;{fg_accent}"),
        format!("ln={fg_accent}"),
        format!("mh={fg_soft}"),
        format!("pi={fg_warning}"),
        format!("so={fg_purple}"),
        format!("do={fg_purple}"),
        format!("bd={fg_warning}"),
        format!("cd={fg_warning}"),
        format!("or=1;{fg_danger}"),
        format!("mi=1;{fg_danger}"),
        format!("su=1;{fg_danger}"),
        format!("sg=1;{fg_warning}"),
        format!("ca={fg_warning}"),
        format!("tw={fg_warning}"),
        format!("ow={fg_warning}"),
        format!("st={fg_warning}"),
        format!("ex=1;{fg_success}"),
    ];

    for ext in [
        "*.rs", "*.go", "*.py", "*.ts", "*.tsx", "*.js", "*.jsx", "*.c", "*.h", "*.cpp", "*.hpp",
        "*.java", "*.kt", "*.rb", "*.sh", "*.zsh", "*.ps1", "*.sql", "*.lua", "*.zig",
    ] {
        pairs.push(format!("{ext}={fg_text}"));
    }
    for ext in [
        "*.json", "*.jsonc", "*.toml", "*.yaml", "*.yml", "*.ini", "*.conf", "*.env", "*.md",
        "*.txt", "*.xml", "*.html", "*.css", "*.scss", "*.dockerfile", "*.tf",
    ] {
        pairs.push(format!("{ext}={fg_soft}"));
    }
    for ext in [
        "*.tar", "*.tgz", "*.gz", "*.xz", "*.bz2", "*.zst", "*.zip", "*.7z", "*.rar", "*.deb",
        "*.rpm", "*.png", "*.jpg", "*.jpeg", "*.gif", "*.webp", "*.svg", "*.ico", "*.pdf", "*.mp4",
        "*.mp3", "*.wav", "*.flac", "*.woff2", "*.ttf", "*.otf",
    ] {
        pairs.push(format!("{ext}={fg_purple}"));
    }
    for ext in [
        "*.lock", "*.log", "*.tmp", "*.bak", "*.swp", "*.pyc", "*.o", "*.a", "*.DS_Store",
    ] {
        pairs.push(format!("{ext}={fg_muted}"));
    }
    pairs.join(":")
}

pub fn generate_tmtheme(t: &ThemeManifest) -> String {
    let name = clean_text(&t.label);
    let bg = &t.bg;
    let fg = &t.text;
    let caret = &t.accent;
    let sel = &t.surface_active;
    let line_hl = &t.surface;
    let muted = &t.muted;
    let soft = &t.soft;
    let accent = &t.accent;
    let success = &t.success;
    let warning = &t.warning;
    let danger = &t.danger;
    let purple = t.purple();
    let blue = t.blue();

    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>name</key>
  <string>velm ({name})</string>
  <key>settings</key>
  <array>
    <dict>
      <key>settings</key>
      <dict>
        <key>background</key><string>{bg}</string>
        <key>foreground</key><string>{fg}</string>
        <key>caret</key><string>{caret}</string>
        <key>selection</key><string>{sel}</string>
        <key>lineHighlight</key><string>{line_hl}</string>
        <key>invisibles</key><string>{muted}</string>
      </dict>
    </dict>
    <dict>
      <key>name</key><string>Comment</string>
      <key>scope</key><string>comment, punctuation.definition.comment</string>
      <key>settings</key><dict><key>foreground</key><string>{muted}</string><key>fontStyle</key><string>italic</string></dict>
    </dict>
    <dict>
      <key>name</key><string>Keyword</string>
      <key>scope</key><string>keyword, storage.type, storage.modifier</string>
      <key>settings</key><dict><key>foreground</key><string>{purple}</string></dict>
    </dict>
    <dict>
      <key>name</key><string>Function</string>
      <key>scope</key><string>entity.name.function, support.function, meta.function-call</string>
      <key>settings</key><dict><key>foreground</key><string>{accent}</string></dict>
    </dict>
    <dict>
      <key>name</key><string>Type &amp; Class</string>
      <key>scope</key><string>entity.name.type, entity.name.class, support.type, support.class</string>
      <key>settings</key><dict><key>foreground</key><string>{blue}</string></dict>
    </dict>
    <dict>
      <key>name</key><string>String</string>
      <key>scope</key><string>string, markup.inline.raw</string>
      <key>settings</key><dict><key>foreground</key><string>{success}</string></dict>
    </dict>
    <dict>
      <key>name</key><string>Number &amp; Constant</string>
      <key>scope</key><string>constant.numeric, constant.language, constant.character</string>
      <key>settings</key><dict><key>foreground</key><string>{warning}</string></dict>
    </dict>
    <dict>
      <key>name</key><string>Variable &amp; Parameter</string>
      <key>scope</key><string>variable, variable.parameter, meta.object-literal.key</string>
      <key>settings</key><dict><key>foreground</key><string>{fg}</string></dict>
    </dict>
    <dict>
      <key>name</key><string>Tag &amp; Attribute</string>
      <key>scope</key><string>entity.name.tag, entity.other.attribute-name</string>
      <key>settings</key><dict><key>foreground</key><string>{accent}</string></dict>
    </dict>
    <dict>
      <key>name</key><string>Operator &amp; Punctuation</string>
      <key>scope</key><string>keyword.operator, punctuation</string>
      <key>settings</key><dict><key>foreground</key><string>{soft}</string></dict>
    </dict>
    <dict>
      <key>name</key><string>Diff Inserted</string>
      <key>scope</key><string>markup.inserted</string>
      <key>settings</key><dict><key>foreground</key><string>{success}</string></dict>
    </dict>
    <dict>
      <key>name</key><string>Diff Deleted</string>
      <key>scope</key><string>markup.deleted</string>
      <key>settings</key><dict><key>foreground</key><string>{danger}</string></dict>
    </dict>
    <dict>
      <key>name</key><string>Diff Changed</string>
      <key>scope</key><string>markup.changed, markup.heading</string>
      <key>settings</key><dict><key>foreground</key><string>{warning}</string></dict>
    </dict>
    <dict>
      <key>name</key><string>Invalid</string>
      <key>scope</key><string>invalid</string>
      <key>settings</key><dict><key>foreground</key><string>{danger}</string></dict>
    </dict>
  </array>
</dict>
</plist>
"#
    )
}

#[derive(Debug, Clone, Serialize)]
pub struct ApplyResult {
    pub command: &'static str,
    pub action: &'static str,
    pub status: &'static str,
    pub theme: String,
    pub label: String,
    pub appearance: String,
    pub surfaces: Vec<String>,
}

pub fn apply_theme(
    paths: &VelmPaths,
    name: &str,
    emit_osc: bool,
) -> Result<ApplyResult, String> {
    if !is_valid_theme_name(name) {
        return Err(format!("Invalid theme name: {name}"));
    }
    let Some((file, _is_local)) = resolve_theme_file(paths, name) else {
        return Err(format!(
            "Unknown theme: {name}\nRun `velm theme list` to view available themes."
        ));
    };
    let t = load_manifest(&file)?;
    t.validate_required_hex(&file)?;

    let config_root = &paths.config_root;
    let cache_root = &paths.cache_root;
    let generated_dir = paths.velm_generated();
    let state = paths.velm_state();

    let bg_l = t.bg.to_ascii_lowercase();
    let surface_l = t.surface.to_ascii_lowercase();
    let sa_l = t.surface_active.to_ascii_lowercase();
    let line_l = t.line.to_ascii_lowercase();
    let text_l = t.text.to_ascii_lowercase();
    let soft_l = t.soft.to_ascii_lowercase();
    let muted_l = t.muted.to_ascii_lowercase();
    let accent_l = t.accent.to_ascii_lowercase();
    let warning_l = t.warning.to_ascii_lowercase();
    let danger_l = t.danger.to_ascii_lowercase();
    let success_l = t.success.to_ascii_lowercase();
    let dp_l = t.diff_plus_bg().to_ascii_lowercase();
    let dpe_l = t.diff_plus_emph().to_ascii_lowercase();
    let dm_l = t.diff_minus_bg().to_ascii_lowercase();
    let dme_l = t.diff_minus_emph().to_ascii_lowercase();

    let mut updated_surfaces: Vec<String> = Vec::new();

    let semantic_json = serde_json::json!({
        "bg": t.bg,
        "surface": t.surface,
        "surface_active": t.surface_active,
        "line": t.line,
        "text": t.text,
        "soft": t.soft,
        "muted": t.muted,
        "accent": t.accent,
        "warning": t.warning,
        "danger": t.danger,
        "success": t.success,
    });
    let theme_json_str = format!(
        "{}\n",
        serde_json::to_string_pretty(&semantic_json).map_err(|e| e.to_string())?
    );
    atomic_write(&paths.velm_config().join("theme.json"), &theme_json_str)
        .map_err(|e| e.to_string())?;
    updated_surfaces.push("theme.json".to_string());

    let omp_cfg = config_root.join("oh-my-posh").join("velm.omp.json");
    if omp_cfg.is_file() {
        if let Ok(raw) = fs::read_to_string(&omp_cfg) {
            if let Ok(mut doc) = serde_json::from_str::<serde_json::Value>(&raw) {
                if let Some(obj) = doc.as_object_mut() {
                    obj.insert("palette".to_string(), semantic_json);
                    if state.join("prompt-layout").is_file() {
                        apply_omp_layout(&mut doc, active_prompt_layout(paths));
                    }
                    if let Ok(rendered) = serde_json::to_string_pretty(&doc) {
                        if atomic_write(&omp_cfg, &format!("{rendered}\n")).is_ok() {
                            updated_surfaces.push("oh-my-posh".to_string());
                        }
                    }
                }
            }
        }
    }

    let rgb_accent = hex_rgb_semi(&t.accent);
    let rgb_soft = hex_rgb_semi(&t.soft);
    let rgb_text = hex_rgb_semi(&t.text);
    let rgb_muted = hex_rgb_semi(&t.muted);
    let rgb_warning = hex_rgb_semi(&t.warning);
    let rgb_success = hex_rgb_semi(&t.success);
    let delta_mode = if t.appearance == "light" {
        "--light"
    } else {
        "--dark"
    };
    let fzf_color = format!(
        "bg+:{surface_l},bg:{bg_l},spinner:{muted_l},hl:{accent_l},fg:{text_l},header:{muted_l},info:{muted_l},pointer:{accent_l},marker:{accent_l},prompt:{accent_l},hl+:{accent_l},border:{line_l},label:{soft_l}"
    );
    let eza_colors = format!(
        "di=1;38;2;{rgb_accent}:ln=38;2;{rgb_accent}:ex=1;38;2;{rgb_success}:da=38;2;{rgb_muted}:sn=38;2;{rgb_muted}:uu=38;2;{rgb_warning}:gu=38;2;{rgb_warning}:ur=38;2;{rgb_soft}:uw=38;2;{rgb_warning}:ux=1;38;2;{rgb_success}:gr=38;2;{rgb_muted}:gw=38;2;{rgb_warning}:gx=1;38;2;{rgb_success}:tr=38;2;{rgb_text}:tw=38;2;{rgb_warning}:tx=1;38;2;{rgb_success}:fi=38;2;{rgb_text}"
    );
    let tmtheme = generate_tmtheme(&t);
    let _ = atomic_write(&generated_dir.join("velm.tmTheme"), &tmtheme);
    let bat_ready = sync_bat_tmtheme(paths, &tmtheme);
    let syntax_theme = if bat_ready { "velm" } else { "ansi" };
    if bat_ready {
        let _ = atomic_write(&generated_dir.join("bat-theme"), "velm\n");
        updated_surfaces.push("bat".to_string());
    } else {
        let _ = fs::remove_file(generated_dir.join("bat-theme"));
    }

    let delta_pager = format!(
        "delta {delta_mode} --line-numbers --navigate --syntax-theme={syntax_theme} --plus-style='syntax {dp_l}' --plus-emph-style='syntax {dpe_l}' --minus-style='syntax {dm_l}' --minus-emph-style='syntax {dme_l}' --file-style='{text_l} bold' --file-decoration-style='{line_l} ul' --hunk-header-style='file line-number syntax' --hunk-header-decoration-style='{line_l} ul' --line-numbers-left-style='{muted_l}' --line-numbers-right-style='{muted_l}' --line-numbers-minus-style='{danger_l}' --line-numbers-plus-style='{success_l}' --line-numbers-zero-style='{muted_l}'"
    );

    let theme_zsh = format!(
        "# Generated by velm theme ({name}). Do not edit directly.\n\
export VELM_THEME='{name}'\n\
export VELM_APPEARANCE='{}'\n\
export VELM_BAT_THEME='{syntax_theme}'\n\
export VELM_COLOR_BG='{bg_l}'\n\
export VELM_COLOR_SURFACE='{surface_l}'\n\
export VELM_COLOR_SURFACE_ACTIVE='{sa_l}'\n\
export VELM_COLOR_LINE='{line_l}'\n\
export VELM_COLOR_TEXT='{text_l}'\n\
export VELM_COLOR_SOFT='{soft_l}'\n\
export VELM_COLOR_MUTED='{muted_l}'\n\
export VELM_COLOR_ACCENT='{accent_l}'\n\
export VELM_COLOR_WARNING='{warning_l}'\n\
export VELM_COLOR_DANGER='{danger_l}'\n\
export VELM_COLOR_SUCCESS='{success_l}'\n\
export VELM_FZF_COLOR='{fzf_color}'\n\
export VELM_EZA_COLORS='{eza_colors}'\n\
export VELM_DELTA_PAGER=\"{delta_pager}\"\n",
        t.appearance
    );
    atomic_write(&generated_dir.join("theme.zsh"), &theme_zsh).map_err(|e| e.to_string())?;
    let ls_colors = generate_ls_colors(&t);
    let _ = atomic_write(&generated_dir.join("ls-colors"), &format!("{ls_colors}\n"));
    updated_surfaces.push("zsh".to_string());

    let atuin_dir = config_root.join("atuin");
    if atuin_dir.is_dir() {
        let atuin_toml = format!(
            "[theme]\nname = \"velm\"\nparent = \"default\"\n\n[colors]\n\
AlertInfo = \"{}\"\nAlertWarn = \"{}\"\nAlertError = \"{}\"\n\
Annotation = \"{}\"\nBase = \"{}\"\nGuidance = \"{}\"\n\
Important = \"{}\"\nTitle = \"{}\"\nMuted = \"{}\"\n\
SyntaxCommand = \"{}\"\nSyntaxFlag = \"{}\"\nSyntaxString = \"{}\"\n\
SyntaxVariable = \"{}\"\nSyntaxOperator = \"{}\"\nSyntaxComment = \"{}\"\n",
            t.accent, t.warning, t.danger, t.muted, t.text, t.soft,
            t.accent, t.text, t.muted, t.accent, t.soft, t.text,
            t.soft, t.muted, t.muted
        );
        atomic_write(&atuin_dir.join("themes").join("velm.toml"), &atuin_toml)
            .map_err(|e| e.to_string())?;
        updated_surfaces.push("atuin".to_string());
    }

    let vivid_dir = config_root.join("vivid");
    let vivid_file = vivid_dir.join("themes").join("velm.yml");
    if vivid_dir.is_dir() || vivid_file.is_file() {
        let strip = |h: &str| h.trim_start_matches('#').to_ascii_lowercase();
        let vivid_yml = format!(
            "colors:\n  text: '{}'\n  soft: '{}'\n  muted: '{}'\n  accent: '{}'\n  success: '{}'\n  warning: '{}'\n  danger: '{}'\n  purple: '{}'\n\
core:\n  normal_text: {{ foreground: text }}\n  regular_file: {{ foreground: text }}\n  reset_to_normal: {{}}\n  \
directory: {{ foreground: accent, font-style: bold }}\n  symlink: {{ foreground: accent }}\n  multi_hard_link: {{ foreground: soft }}\n  \
fifo: {{ foreground: warning }}\n  socket: {{ foreground: purple }}\n  door: {{ foreground: purple }}\n  \
block_device: {{ foreground: warning }}\n  character_device: {{ foreground: warning }}\n  \
broken_symlink: {{ foreground: danger, font-style: bold }}\n  missing_symlink_target: {{ foreground: danger, font-style: bold }}\n  \
setuid: {{ foreground: danger, font-style: bold }}\n  setgid: {{ foreground: warning, font-style: bold }}\n  \
file_with_capability: {{ foreground: warning }}\n  sticky_other_writable: {{ foreground: warning }}\n  \
other_writable: {{ foreground: warning }}\n  sticky: {{ foreground: warning }}\n  \
executable_file: {{ foreground: success, font-style: bold }}\n\
text:\n  special: {{ foreground: soft }}\n  todo: {{ foreground: warning, font-style: bold }}\n  \
licenses: {{ foreground: muted }}\n  configuration: {{ foreground: soft }}\n  other: {{ foreground: text }}\n\
markup: {{ foreground: soft }}\nprogramming:\n  source: {{ foreground: text }}\ntooling: {{ foreground: soft }}\n\
continuous-integration: {{ foreground: soft }}\nmedia: {{ foreground: purple }}\noffice: {{ foreground: purple }}\n\
archives: {{ foreground: purple }}\nexecutable: {{ foreground: success, font-style: bold }}\nunimportant: {{ foreground: muted }}\n",
            strip(&t.text), strip(&t.soft), strip(&t.muted), strip(&t.accent),
            strip(&t.success), strip(&t.warning), strip(&t.danger), strip(t.purple()),
        );
        atomic_write(&vivid_file, &vivid_yml).map_err(|e| e.to_string())?;
        let _ = atomic_write(
            &cache_root.join("velm").join("ls-colors"),
            &format!("{ls_colors}\n"),
        );
        updated_surfaces.push("vivid".to_string());
    }

    let ghostty_cfg = config_root.join("ghostty").join("config");
    if ghostty_cfg.is_file() {
        let mut pal_lines = String::new();
        for (idx, slot) in t.ansi_slots().iter().enumerate() {
            if let Some(hex) = slot {
                pal_lines.push_str(&format!("palette = {idx}={}\n", hex.to_ascii_lowercase()));
            }
        }
        let ghostty_theme = format!(
            "# Generated by velm theme ({name}). Do not edit directly.\n\
background = {bg_l}\nforeground = {text_l}\ncursor-color = {accent_l}\n\
selection-background = {sa_l}\nselection-foreground = {text_l}\n\
window-theme = {}\nsplit-divider-color = {line_l}\n{pal_lines}",
            t.appearance
        );
        atomic_write(&generated_dir.join("ghostty.theme"), &ghostty_theme)
            .map_err(|e| e.to_string())?;
        #[cfg(unix)]
        {
            let in_tmux = env::var_os("TMUX").is_some_and(|v| !v.is_empty());
            let reload = env::var("VELM_GHOSTTY_LIVE_RELOAD").ok().as_deref() != Some("0");
            if !in_tmux && reload && find_on_path("pkill").is_some() {
                let _ = Command::new("pkill").args(["-USR2", "-x", "ghostty"]).output();
            }
        }
        updated_surfaces.push("ghostty".to_string());
    }

    let tmux_cfg = config_root.join("tmux").join("tmux.conf");
    if tmux_cfg.is_file() {
        let tmux_theme_path = generated_dir.join("tmux.theme");
        let tmux_theme = format!(
            "# Generated by velm theme ({name}). Do not edit directly.\n\
set -g status-style \"bg={bg_l},fg={muted_l}\"\n\
set -g status-left \"#[fg={soft_l}] #S #[fg={line_l}]│#[default]\"\n\
set -g status-right \"#[fg={muted_l}]#{{?#{{!=:#{{E:USER}},}},#{{E:USER}}@,}}#H  %H:%M #[default]\"\n\
set -g window-status-format \"#[fg={muted_l}] #I #W  \"\n\
set -g window-status-current-format \"#[fg={text_l}] #I #W #[fg={accent_l}]• #[default]\"\n\
set -g pane-border-style \"fg={line_l}\"\n\
set -g pane-active-border-style \"fg={accent_l}\"\n\
set -g mode-style \"bg={sa_l},fg={text_l}\"\n\
set -g message-style \"bg={surface_l},fg={accent_l}\"\n"
        );
        atomic_write(&tmux_theme_path, &tmux_theme).map_err(|e| e.to_string())?;
        #[cfg(unix)]
        {
            if env::var_os("TMUX").is_some_and(|v| !v.is_empty()) && find_on_path("tmux").is_some()
            {
                let _ = Command::new("tmux")
                    .arg("source-file")
                    .arg(&tmux_theme_path)
                    .output();
            }
        }
        updated_surfaces.push("tmux".to_string());
    }

    if let Some(local_app_data) = env::var_os("LOCALAPPDATA") {
        let frag = PathBuf::from(local_app_data)
            .join("Microsoft")
            .join("Windows Terminal")
            .join("Fragments")
            .join("velm")
            .join("velm.json");
        if frag.is_file() {
            if let Ok(raw) = fs::read_to_string(&frag) {
                if let Ok(mut wt) = serde_json::from_str::<serde_json::Value>(&raw) {
                    if let Some(profs) = wt.get_mut("profiles").and_then(|v| v.as_array_mut()) {
                        for prof in profs {
                            if prof.get("guid").and_then(|v| v.as_str()) == Some(WT_PROFILE_GUID) {
                                if let Some(obj) = prof.as_object_mut() {
                                    obj.insert(
                                        "tabColor".to_string(),
                                        serde_json::Value::String(t.bg.clone()),
                                    );
                                }
                            }
                        }
                    }
                    if let Some(scheme) = wt
                        .get_mut("schemes")
                        .and_then(|v| v.as_array_mut())
                        .and_then(|arr| arr.first_mut())
                        .and_then(|v| v.as_object_mut())
                    {
                        scheme.insert("background".into(), t.bg.clone().into());
                        scheme.insert("foreground".into(), t.text.clone().into());
                        scheme.insert("cursorColor".into(), t.accent.clone().into());
                        scheme.insert("selectionBackground".into(), t.surface_active.clone().into());
                        let ansi_keys = [
                            "black", "red", "green", "yellow", "blue", "purple", "cyan", "white",
                            "brightBlack", "brightRed", "brightGreen", "brightYellow",
                            "brightBlue", "brightPurple", "brightCyan", "brightWhite",
                        ];
                        for (key, val) in ansi_keys.iter().zip(t.ansi_slots()) {
                            if let Some(hex) = val {
                                scheme.insert((*key).to_string(), hex.to_string().into());
                            }
                        }
                        if let Ok(rendered) = serde_json::to_string_pretty(&wt) {
                            if atomic_write(&frag, &format!("{rendered}\n")).is_ok() {
                                updated_surfaces.push("windows-terminal".to_string());
                            }
                        }
                    }
                }
            }
        }
    }

    let lg_dir = config_root.join("lazygit");
    if lg_dir.is_dir() {
        let lg_pager = if find_on_path("delta").is_some() {
            format!(
                "git:\n  pagers:\n    - colorArg: always\n      pager: delta {delta_mode} --paging=never --line-numbers --syntax-theme={syntax_theme} --plus-style='syntax {dp_l}' --plus-emph-style='syntax {dpe_l}' --minus-style='syntax {dm_l}' --minus-emph-style='syntax {dme_l}' --file-style='{text_l} bold' --file-decoration-style='{line_l} ul' --hunk-header-style='file line-number syntax' --hunk-header-decoration-style='{line_l} ul' --line-numbers-left-style='{muted_l}' --line-numbers-right-style='{muted_l}' --line-numbers-minus-style='{danger_l}' --line-numbers-plus-style='{success_l}' --line-numbers-zero-style='{muted_l}'\n"
            )
        } else {
            String::new()
        };
        let lg_yml = format!(
            "gui:\n  nerdFontsVersion: \"3\"\n  showFileTree: true\n  showRandomTip: false\n  showCommandLog: false\n  border: single\n  theme:\n    activeBorderColor:\n      - \"{}\"\n      - bold\n    inactiveBorderColor:\n      - \"{}\"\n    searchingActiveBorderColor:\n      - \"{}\"\n      - bold\n    optionsTextColor:\n      - \"{}\"\n    selectedLineBgColor:\n      - \"{}\"\n    inactiveViewSelectedLineBgColor:\n      - \"{}\"\n    cherryPickedCommitBgColor:\n      - \"{}\"\n    cherryPickedCommitFgColor:\n      - \"{}\"\n    markedBaseCommitBgColor:\n      - \"{}\"\n    markedBaseCommitFgColor:\n      - \"{}\"\n    unstagedChangesColor:\n      - \"{}\"\n    defaultFgColor:\n      - \"{}\"\n{lg_pager}",
            t.accent, t.line, t.warning, t.accent, t.surface_active, t.surface,
            t.surface_active, t.accent, t.surface_active, t.warning, t.danger, t.text
        );
        atomic_write(&lg_dir.join("config.yml"), &lg_yml).map_err(|e| e.to_string())?;
        updated_surfaces.push("lazygit".to_string());
    }

    let yazi_dir = config_root.join("yazi");
    if yazi_dir.is_dir() {
        let yazi_toml = format!(
            "[mgr]\ncwd = {{ fg = \"{}\", bold = true }}\nhovered = {{ fg = \"{}\", bg = \"{}\", bold = true }}\npreview_hovered = {{ underline = true }}\nfind_keyword = {{ fg = \"{}\", bold = true, underline = true }}\nfind_position = {{ fg = \"{}\", bg = \"reset\" }}\nmarker_copied = {{ fg = \"{}\", bg = \"{}\" }}\nmarker_cut = {{ fg = \"{}\", bg = \"{}\" }}\nmarker_marked = {{ fg = \"{}\", bg = \"{}\" }}\nmarker_selected = {{ fg = \"{}\", bg = \"{}\" }}\nborder_symbol = \"│\"\nborder_style = {{ fg = \"{}\" }}\n\n\
[tabs]\nactive = {{ fg = \"{}\", bg = \"{}\", bold = true }}\ninactive = {{ fg = \"{}\", bg = \"{}\" }}\n\n\
[mode]\nnormal_main = {{ fg = \"{}\", bg = \"{}\", bold = true }}\nnormal_alt = {{ fg = \"{}\", bg = \"{}\" }}\nselect_main = {{ fg = \"{}\", bg = \"{}\", bold = true }}\nselect_alt = {{ fg = \"{}\", bg = \"{}\" }}\nunset_main = {{ fg = \"{}\", bg = \"{}\", bold = true }}\nunset_alt = {{ fg = \"{}\", bg = \"{}\" }}\n\n\
[status]\noverall = {{ fg = \"{}\", bg = \"{}\" }}\nsep_left = {{ open = \"\", close = \"\" }}\nsep_right = {{ open = \"\", close = \"\" }}\nprogress_label = {{ fg = \"{}\", bold = true }}\nprogress_normal = {{ fg = \"{}\", bg = \"{}\" }}\nprogress_error = {{ fg = \"{}\", bg = \"{}\" }}\nperm_type = {{ fg = \"{}\" }}\nperm_read = {{ fg = \"{}\" }}\nperm_write = {{ fg = \"{}\" }}\nperm_exec = {{ fg = \"{}\" }}\nperm_sep = {{ fg = \"{}\" }}\n\n\
[input]\nborder = {{ fg = \"{}\" }}\ntitle = {{ fg = \"{}\" }}\nvalue = {{ fg = \"{}\" }}\nselected = {{ bg = \"{}\" }}\n\n\
[pick]\nborder = {{ fg = \"{}\" }}\nactive = {{ fg = \"{}\", bold = true }}\ninactive = {{ fg = \"{}\" }}\n\n\
[confirm]\nborder = {{ fg = \"{}\" }}\ntitle = {{ fg = \"{}\", bold = true }}\ncontent = {{ fg = \"{}\" }}\nbtn_yes = {{ fg = \"{}\", bg = \"{}\", bold = true }}\nbtn_no = {{ fg = \"{}\", bg = \"{}\" }}\n\n\
[which]\nmask = {{ bg = \"{}\" }}\ncand = {{ fg = \"{}\" }}\nrest = {{ fg = \"{}\" }}\ndesc = {{ fg = \"{}\" }}\nseparator = \" · \"\nseparator_style = {{ fg = \"{}\" }}\n\n\
[notify]\ntitle_info = {{ fg = \"{}\" }}\ntitle_warn = {{ fg = \"{}\" }}\ntitle_error = {{ fg = \"{}\" }}\n\n\
[help]\non = {{ fg = \"{}\" }}\nrun = {{ fg = \"{}\" }}\ndesc = {{ fg = \"{}\" }}\nhovered = {{ fg = \"{}\", bg = \"{}\", bold = true }}\nfooter = {{ fg = \"{}\", bg = \"{}\" }}\n",
            t.accent, t.text, t.surface_active, t.warning, t.soft,
            t.success, t.success, t.danger, t.danger, t.accent, t.accent, t.warning, t.warning, t.line,
            t.bg, t.accent, t.soft, t.surface,
            t.bg, t.accent, t.text, t.surface, t.bg, t.warning, t.text, t.surface, t.bg, t.danger, t.text, t.surface,
            t.soft, t.surface, t.text, t.accent, t.surface_active, t.danger, t.surface_active, t.accent, t.soft, t.warning, t.success, t.muted,
            t.accent, t.text, t.text, t.surface_active,
            t.accent, t.accent, t.soft,
            t.warning, t.text, t.soft, t.bg, t.accent, t.text, t.surface_active,
            t.bg, t.accent, t.muted, t.soft, t.line,
            t.accent, t.warning, t.danger,
            t.accent, t.soft, t.text, t.text, t.surface_active, t.muted, t.surface
        );
        atomic_write(&yazi_dir.join("theme.toml"), &yazi_toml).map_err(|e| e.to_string())?;
        updated_surfaces.push("yazi".to_string());
    }

    let btop_dir = config_root.join("btop");
    if btop_dir.is_dir() {
        let btop_theme = format!(
            "theme[main_bg]=\"{}\"\ntheme[main_fg]=\"{}\"\ntheme[title]=\"{}\"\ntheme[hi_fg]=\"{}\"\n\
theme[selected_bg]=\"{}\"\ntheme[selected_fg]=\"{}\"\ntheme[inactive_fg]=\"{}\"\n\
theme[graph_text]=\"{}\"\ntheme[meter_bg]=\"{}\"\ntheme[proc_misc]=\"{}\"\n\
theme[cpu_box]=\"{}\"\ntheme[mem_box]=\"{}\"\ntheme[net_box]=\"{}\"\ntheme[proc_box]=\"{}\"\ntheme[div_line]=\"{}\"\n\
theme[temp_start]=\"{}\"\ntheme[temp_mid]=\"{}\"\ntheme[temp_end]=\"{}\"\n\
theme[cpu_start]=\"{}\"\ntheme[cpu_mid]=\"{}\"\ntheme[cpu_end]=\"{}\"\n\
theme[free_start]=\"{}\"\ntheme[free_mid]=\"{}\"\ntheme[free_end]=\"{}\"\n\
theme[cached_start]=\"{}\"\ntheme[cached_mid]=\"{}\"\ntheme[cached_end]=\"{}\"\n\
theme[available_start]=\"{}\"\ntheme[available_mid]=\"{}\"\ntheme[available_end]=\"{}\"\n\
theme[used_start]=\"{}\"\ntheme[used_mid]=\"{}\"\ntheme[used_end]=\"{}\"\n\
theme[download_start]=\"{}\"\ntheme[download_mid]=\"{}\"\ntheme[download_end]=\"{}\"\n\
theme[upload_start]=\"{}\"\ntheme[upload_mid]=\"{}\"\ntheme[upload_end]=\"{}\"\n\
theme[process_start]=\"{}\"\ntheme[process_mid]=\"{}\"\ntheme[process_end]=\"{}\"\n",
            t.bg, t.text, t.text, t.accent, t.surface_active, t.text, t.muted,
            t.soft, t.surface, t.soft, t.line, t.line, t.line, t.line, t.line,
            t.success, t.warning, t.danger, t.accent, t.warning, t.danger,
            t.success, t.accent, t.soft, t.accent, t.soft, t.muted,
            t.success, t.accent, t.soft, t.accent, t.warning, t.danger,
            t.accent, t.success, t.soft, t.warning, t.danger, t.soft,
            t.accent, t.warning, t.danger
        );
        atomic_write(&btop_dir.join("themes").join("velm.theme"), &btop_theme)
            .map_err(|e| e.to_string())?;
        updated_surfaces.push("btop".to_string());
    }

    atomic_write(&state.join("theme"), &format!("{name}\n")).map_err(|e| e.to_string())?;
    let _ = directive::emit_reload_theme();

    if emit_osc {
        emit_live_osc(&t);
    }

    Ok(ApplyResult {
        command: "theme",
        action: "set",
        status: "applied",
        theme: name.to_string(),
        label: t.label,
        appearance: t.appearance,
        surfaces: updated_surfaces,
    })
}

fn emit_live_osc(t: &ThemeManifest) {
    let no_color = env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty());
    let dumb = env::var("TERM").ok().as_deref() == Some("dumb");
    let in_tmux = env::var_os("TMUX").is_some_and(|v| !v.is_empty());
    let enabled = env::var("VELM_LIVE_OSC").ok().as_deref() != Some("0");
    if no_color || dumb || in_tmux || !enabled || !io::stdout().is_terminal() {
        return;
    }
    let mut seq = format!(
        "\x1b]11;{}\x07\x1b]10;{}\x07\x1b]12;{}\x07",
        t.bg, t.text, t.accent
    );
    for (idx, slot) in t.ansi_slots().iter().enumerate() {
        if let Some(hex) = slot {
            seq.push_str(&format!("\x1b]4;{idx};{hex}\x07"));
        }
    }
    let mut stdout = io::stdout().lock();
    let _ = stdout.write_all(seq.as_bytes());
    let _ = stdout.flush();
}

pub fn render_list(
    paths: &VelmPaths,
    format: OutputFormat,
    color: ColorMode,
    out: &mut impl Write,
) -> io::Result<()> {
    let active = active_theme_name(paths);
    let catalog = list_catalog(paths);
    match format {
        OutputFormat::Json => {
            #[derive(Serialize)]
            struct Item {
                name: String,
                label: String,
                appearance: String,
                active: bool,
                description: String,
            }
            #[derive(Serialize)]
            struct Payload {
                command: &'static str,
                action: &'static str,
                active: String,
                themes: Vec<Item>,
            }
            let themes = catalog
                .into_iter()
                .map(|c| {
                    let is_active = c.name == active;
                    Item {
                        name: c.name,
                        label: c.label,
                        appearance: c.appearance,
                        active: is_active,
                        description: c.description,
                    }
                })
                .collect();
            let s = serde_json::to_string(&Payload {
                command: "theme",
                action: "list",
                active,
                themes,
            })
            .map_err(io::Error::other)?;
            writeln!(out, "{s}")
        }
        OutputFormat::Plain => {
            for c in catalog {
                let is_active = u8::from(c.name == active);
                writeln!(
                    out,
                    "theme\t{}\t{}\t{}\t{is_active}\t{}",
                    clean_text(&c.name),
                    clean_text(&c.label),
                    clean_text(&c.appearance),
                    clean_text(&c.description)
                )?;
            }
            Ok(())
        }
        OutputFormat::Human => {
            let r = Renderer::new(OutputFormat::Human, color, paths);
            r.title(out, "themes")?;
            r.section(out, "Available")?;
            for c in catalog {
                let origin = if c.local { " · local" } else { "" };
                if c.name == active {
                    r.row(
                        out,
                        &c.name,
                        &format!("active · {}{origin} · {}", c.appearance, c.description),
                        Tone::Accent,
                    )?;
                } else {
                    r.row(
                        out,
                        &c.name,
                        &format!("{}{origin} · {}", c.appearance, c.description),
                        Tone::Text,
                    )?;
                }
            }
            Ok(())
        }
    }
}

pub fn render_status(
    paths: &VelmPaths,
    format: OutputFormat,
    color: ColorMode,
    out: &mut impl Write,
) -> io::Result<()> {
    let active = active_theme_name(paths);
    let mut label = active.clone();
    let mut appearance = "dark".to_string();
    let mut desc = String::new();
    let mut bg = String::new();
    let mut accent = String::new();
    if let Some((file, _)) = resolve_theme_file(paths, &active) {
        if let Ok(m) = load_manifest(&file) {
            label = m.label;
            appearance = m.appearance;
            desc = m.description;
            bg = m.bg;
            accent = m.accent;
        }
    }
    match format {
        OutputFormat::Json => {
            let payload = serde_json::json!({
                "command": "theme",
                "action": "status",
                "theme": active,
                "label": label,
                "appearance": appearance,
                "description": desc,
            });
            writeln!(
                out,
                "{}",
                serde_json::to_string(&payload).map_err(io::Error::other)?
            )
        }
        OutputFormat::Plain => writeln!(
            out,
            "theme\tstatus\t{}\t{}\t{}",
            clean_text(&active),
            clean_text(&label),
            clean_text(&appearance)
        ),
        OutputFormat::Human => {
            let r = Renderer::new(OutputFormat::Human, color, paths);
            r.title(out, "theme")?;
            r.row(out, "Active", &format!("{active} ({label})"), Tone::Accent)?;
            let layout = active_prompt_layout(paths);
            let syntax = read_trimmed_file(&paths.velm_generated().join("bat-theme"))
                .unwrap_or_else(|| "ansi".to_string());
            r.row(out, "Appearance", &appearance, Tone::Text)?;
            r.row(out, "Layout", layout.as_str(), Tone::Text)?;
            r.row(out, "Syntax", &syntax, Tone::Muted)?;
            if !bg.is_empty() && !accent.is_empty() {
                r.row(out, "Palette", &format!("bg {bg} · accent {accent}"), Tone::Text)?;
            }
            if !desc.is_empty() {
                r.meta(out, &desc)?;
            }
            Ok(())
        }
    }
}

pub fn render_applied(
    result: &ApplyResult,
    format: OutputFormat,
    color: ColorMode,
    paths: &VelmPaths,
    out: &mut impl Write,
) -> io::Result<()> {
    match format {
        OutputFormat::Json => {
            let s = serde_json::to_string(result).map_err(io::Error::other)?;
            writeln!(out, "{s}")
        }
        OutputFormat::Plain => writeln!(
            out,
            "theme\tapplied\t{}\t{}\t{}",
            clean_text(&result.theme),
            clean_text(&result.label),
            clean_text(&result.appearance)
        ),
        OutputFormat::Human => {
            let r = Renderer::new(OutputFormat::Human, color, paths);
            r.title(out, "theme")?;
            r.section(out, "Applied")?;
            r.row(
                out,
                "Theme",
                &format!("{} ({})", result.theme, result.label),
                Tone::Accent,
            )?;
            r.row(out, "Appearance", &result.appearance, Tone::Text)?;
            r.row(out, "Updated", &result.surfaces.join(", "), Tone::Text)?;
            r.outcome(out, Tone::Success, &format!("Theme set · {}", result.theme))
        }
    }
}

pub fn render_audits(
    audits: &[ThemeAudit],
    format: OutputFormat,
    color: ColorMode,
    paths: &VelmPaths,
    out: &mut impl Write,
) -> io::Result<()> {
    let total_errors: usize = audits.iter().map(|a| a.errors).sum();
    match format {
        OutputFormat::Json => {
            let payload = serde_json::json!({
                "command": "theme",
                "action": "check",
                "ok": total_errors == 0,
                "themes": audits,
            });
            writeln!(
                out,
                "{}",
                serde_json::to_string(&payload).map_err(io::Error::other)?
            )
        }
        OutputFormat::Plain => {
            for a in audits {
                let st = if a.ok { "pass" } else { "fail" };
                writeln!(
                    out,
                    "theme_check\t{st}\t{}\t{}\t{}\t{}",
                    clean_text(&a.name),
                    clean_text(&a.appearance),
                    a.errors,
                    a.warnings
                )?;
                for issue in &a.issues {
                    writeln!(
                        out,
                        "issue\t{}\t{}\t{}\t{}",
                        clean_text(&a.name),
                        issue.severity,
                        issue.code,
                        clean_text(&issue.message)
                    )?;
                }
            }
            Ok(())
        }
        OutputFormat::Human => {
            let r = Renderer::new(OutputFormat::Human, color, paths);
            r.title(out, "theme check")?;
            r.section(out, "Palettes")?;
            for a in audits {
                if a.ok {
                    r.row(
                        out,
                        &a.name,
                        &format!("{} {} · WCAG + OKLCH + ANSI pass", r.glyphs.ok, a.appearance),
                        Tone::Success,
                    )?;
                } else {
                    r.attention(
                        out,
                        true,
                        &a.name,
                        &format!("{} error(s) in {} palette", a.errors, a.appearance),
                    )?;
                    for issue in &a.issues {
                        r.row(out, issue.code, &issue.message, Tone::Warning)?;
                    }
                }
            }
            if total_errors == 0 {
                r.outcome(
                    out,
                    Tone::Success,
                    &format!("All {} theme(s) passed perceptual & contrast checks", audits.len()),
                )
            } else {
                r.outcome(
                    out,
                    Tone::Danger,
                    &format!("{total_errors} contrast/perceptual error(s) found"),
                )
            }
        }
    }
}


pub fn render_layout(
    layout: PromptLayout,
    format: OutputFormat,
    color: ColorMode,
    paths: &VelmPaths,
    out: &mut impl Write,
) -> io::Result<()> {
    match format {
        OutputFormat::Json => {
            let payload = serde_json::json!({
                "command": "theme",
                "action": "layout",
                "layout": layout.as_str(),
            });
            writeln!(
                out,
                "{}",
                serde_json::to_string(&payload).map_err(io::Error::other)?
            )
        }
        OutputFormat::Plain => writeln!(out, "theme\tlayout\t{}", layout.as_str()),
        OutputFormat::Human => {
            let r = Renderer::new(OutputFormat::Human, color, paths);
            r.title(out, "theme layout")?;
            r.row(out, "Prompt", layout.as_str(), Tone::Accent)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_repo_themes_pass_full_audit() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("dot_config")
            .join("velm")
            .join("themes");
        let mut count = 0usize;
        for entry in fs::read_dir(&dir).unwrap().flatten() {
            let p = entry.path();
            if p.extension().is_some_and(|e| e == "json") {
                let m = load_manifest(&p).unwrap();
                let audit = audit_theme(&m);
                assert!(audit.ok, "Theme {} failed audit: {:?}", m.name, audit.issues);
                count += 1;
            }
        }
        assert!(count >= 4);
    }

    #[test]
    fn audit_catches_hue_collision_and_light_ansi_pole_bug() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("dot_config")
            .join("velm")
            .join("themes");
        let mut m = load_manifest(&dir.join("alabaster-slate.json")).unwrap();
        m.ansi_15 = m.ansi_0.clone();
        let audit = audit_theme(&m);
        assert!(!audit.ok);
        assert!(audit.issues.iter().any(|i| i.code == "ansi_light_poles"));

        let mut dark = load_manifest(&dir.join("carbon-amber.json")).unwrap();
        dark.warning = dark.accent.clone();
        let dark_audit = audit_theme(&dark);
        assert!(!dark_audit.ok);
        assert!(dark_audit.issues.iter().any(|i| i.code == "hue_collision"));
    }

    #[test]
    fn ls_colors_and_tmtheme_generate_cleanly() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("dot_config")
            .join("velm")
            .join("themes");
        let m = load_manifest(&dir.join("obsidian-slate.json")).unwrap();
        let lsc = generate_ls_colors(&m);
        assert!(lsc.contains("di=1;38;2;"));
        assert!(lsc.contains("ex=1;38;2;"));
        assert!(lsc.contains("*.rs=38;2;"));
        let tm = generate_tmtheme(&m);
        assert!(tm.contains("<plist version=\"1.0\">"));
        assert!(tm.contains(&m.accent));
    }

    #[test]
    fn prompt_layout_toggles_between_compact_and_two_line() {
        let omp_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("dot_config")
            .join("oh-my-posh")
            .join("velm.omp.json");
        let raw = fs::read_to_string(&omp_path).unwrap();
        let mut doc: serde_json::Value = serde_json::from_str(&raw).unwrap();
        apply_omp_layout(&mut doc, PromptLayout::TwoLine);
        assert_eq!(doc["blocks"].as_array().unwrap().len(), 2);
        assert_eq!(doc["blocks"][1]["newline"], true);

        apply_omp_layout(&mut doc, PromptLayout::Compact);
        assert_eq!(doc["blocks"].as_array().unwrap().len(), 1);
    }
}
