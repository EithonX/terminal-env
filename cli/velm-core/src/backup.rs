use std::fs;
use std::io::{self, Write};
#[cfg(windows)]
use std::path::PathBuf;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;

use crate::paths::VelmPaths;
use crate::ui::{clean_text, ColorMode, OutputFormat, Renderer, Tone};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackupFormat {
    Path,
    Human,
    Plain,
    Json,
}

impl BackupFormat {
    pub fn parse(value: &str) -> Result<Self, String> {
        match value.to_ascii_lowercase().as_str() {
            "path" => Ok(Self::Path),
            "human" => Ok(Self::Human),
            "plain" => Ok(Self::Plain),
            "json" => Ok(Self::Json),
            other => Err(format!("Invalid format: {other}")),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct BackupReport {
    pub command: &'static str,
    pub status: &'static str,
    pub archive: String,
    pub bytes: u64,
    pub with_history: bool,
}

/// Howard Hinnant civil-from-days UTC timestamp formatter (`YYYYMMDDTHHMMSSZ`),
/// avoiding external datetime crates.
pub fn utc_stamp(secs_since_epoch: u64) -> String {
    let days = (secs_since_epoch / 86_400) as i64;
    let rem = secs_since_epoch % 86_400;
    let hour = rem / 3600;
    let min = (rem % 3600) / 60;
    let sec = rem % 60;

    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let mut y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    if m <= 2 {
        y += 1;
    }
    format!("{y:04}{m:02}{d:02}T{hour:02}{min:02}{sec:02}Z")
}

pub fn create_backup(paths: &VelmPaths, with_history: bool) -> Result<BackupReport, (u8, String)> {
    let root = paths.velm_state().join("backups").join("manual");
    fs::create_dir_all(&root).map_err(|e| (1, format!("Could not create backup dir: {e}")))?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&root, fs::Permissions::from_mode(0o700));
    }

    let now_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let stamp = utc_stamp(now_secs);
    let ext = if cfg!(windows) { "zip" } else { "tar.gz" };
    let mut out_path = root.join(format!("manual-{stamp}.{ext}"));
    if out_path.exists() {
        out_path = root.join(format!("manual-{stamp}-{}.{ext}", std::process::id()));
    }

    #[cfg(not(windows))]
    let (base_items, hist_items): (&[&str], &[&str]) = (
        &[
            ".zshenv",
            ".config/zsh",
            ".config/oh-my-posh",
            ".config/atuin",
            ".config/ghostty",
            ".config/tmux",
            ".config/lazygit",
            ".config/yazi",
            ".config/btop",
            ".config/velm",
            ".config/vivid/themes/velm.yml",
        ],
        &[".local/state/zsh", ".local/share/atuin"],
    );

    #[cfg(windows)]
    let (base_items, hist_items): (&[&str], &[&str]) = (
        &[
            r".config\oh-my-posh",
            r".config\atuin",
            r".config\lazygit",
            r".config\yazi",
            r".config\velm",
        ],
        &[r".local\share\atuin"],
    );

    let mut items: Vec<&str> = Vec::new();
    for rel in base_items {
        if paths.home.join(rel).exists() {
            items.push(rel);
        }
    }
    if with_history {
        for rel in hist_items {
            if paths.home.join(rel).exists() {
                items.push(rel);
            }
        }
    }

    if items.is_empty() {
        return Err((1, "Nothing to back up.".to_string()));
    }

    #[cfg(not(windows))]
    {
        let status = Command::new("tar")
            .arg("-C")
            .arg(&paths.home)
            .arg("-czf")
            .arg(&out_path)
            .args(&items)
            .status()
            .map_err(|e| (1, format!("Failed to run tar: {e}")))?;
        if !status.success() {
            return Err((1, format!("tar failed with status {status}")));
        }
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&out_path, fs::Permissions::from_mode(0o600));
    }

    #[cfg(windows)]
    {
        let full_paths: Vec<PathBuf> = items.iter().map(|r| paths.home.join(r)).collect();
        let escaped: Vec<String> = full_paths
            .iter()
            .map(|p| format!("'{}'", p.to_string_lossy().replace('\'', "''")))
            .collect();
        let dest_esc = out_path.to_string_lossy().replace('\'', "''");
        let ps_cmd = format!(
            "$ErrorActionPreference='Stop'; Compress-Archive -Path @({}) -DestinationPath '{}' -CompressionLevel Optimal",
            escaped.join(","),
            dest_esc
        );
        let status = Command::new("pwsh")
            .args(["-NoLogo", "-NoProfile", "-Command", &ps_cmd])
            .status()
            .map_err(|e| (1, format!("Failed to run pwsh Compress-Archive: {e}")))?;
        if !status.success() {
            return Err((1, format!("Compress-Archive failed with status {status}")));
        }
    }

    let bytes = fs::metadata(&out_path).map(|m| m.len()).unwrap_or(0);
    let archive = clean_text(&out_path.to_string_lossy());

    Ok(BackupReport {
        command: "backup",
        status: "created",
        archive,
        bytes,
        with_history,
    })
}

pub fn render_backup(
    report: &BackupReport,
    format: BackupFormat,
    color: ColorMode,
    paths: &VelmPaths,
    out: &mut impl Write,
) -> io::Result<()> {
    match format {
        BackupFormat::Path => writeln!(out, "{}", report.archive),
        BackupFormat::Json => {
            let s = serde_json::to_string(report).map_err(io::Error::other)?;
            writeln!(out, "{s}")
        }
        BackupFormat::Plain => writeln!(
            out,
            "backup\tcreated\t{}\t{}\t{}",
            report.archive,
            report.bytes,
            u8::from(report.with_history)
        ),
        BackupFormat::Human => {
            let r = Renderer::new(OutputFormat::Human, color, paths);
            r.title(out, "backup")?;
            r.section(out, "Created")?;
            r.row(out, "Archive", &report.archive, Tone::Text)?;
            let scope = if report.with_history {
                "configuration + history"
            } else {
                "configuration"
            };
            r.row(out, "Scope", scope, Tone::Text)?;
            r.row(out, "Size", &format!("{} bytes", report.bytes), Tone::Text)?;
            r.outcome(out, Tone::Success, "Backup created")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utc_stamp_formats_known_epochs() {
        assert_eq!(utc_stamp(0), "19700101T000000Z");
        assert_eq!(utc_stamp(1_700_000_000), "20231114T221320Z");
        assert_eq!(utc_stamp(1_735_689_599), "20241231T235959Z");
    }
}
