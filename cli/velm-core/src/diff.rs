use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::paths::{read_trimmed_file, VelmPaths};
use crate::ui::{clean_text, ColorMode, OutputFormat, Renderer, Tone};

#[derive(Debug, Clone, Serialize)]
pub struct DiffEntry {
    pub status: &'static str,
    pub target: String,
    pub source_rel: String,
    pub added: usize,
    pub removed: usize,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub preview: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DiffSummary {
    pub checked: usize,
    pub clean: usize,
    pub modified: usize,
    pub missing: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct DiffReport {
    pub command: &'static str,
    pub profile: String,
    pub summary: DiffSummary,
    pub entries: Vec<DiffEntry>,
}

/// Dynamic theme-mutated files are intentionally excluded from static drift checks
fn is_theme_mutated_surface(target_rel: &str) -> bool {
    matches!(
        target_rel,
        ".config/velm/theme.json"
            | ".config/oh-my-posh/velm.omp.json"
            | ".config/atuin/themes/velm.toml"
            | ".config/vivid/themes/velm.yml"
            | ".config/lazygit/config.yml"
            | ".config/yazi/theme.toml"
            | ".config/btop/themes/velm.theme"
    ) || target_rel.starts_with(".config/velm/generated/")
        || target_rel.starts_with(".config/velm/local")
}

fn map_chezmoi_rel(src_rel: &str) -> Option<String> {
    if src_rel.ends_with(".tmpl") {
        return None;
    }
    let mut parts: Vec<String> = Vec::new();
    for seg in src_rel.split('/') {
        let mut s = seg;
        if let Some(rest) = s.strip_prefix("executable_") {
            s = rest;
        }
        if let Some(rest) = s.strip_prefix("dot_") {
            parts.push(format!(".{rest}"));
        } else {
            parts.push(s.to_string());
        }
    }
    Some(parts.join("/"))
}

fn should_skip_for_platform(target_rel: &str, profile: &str) -> bool {
    if target_rel.starts_with(".config/windows-terminal/") {
        return true;
    }
    if cfg!(windows) {
        target_rel.starts_with(".local/bin/velm")
            || target_rel.starts_with(".local/lib/velm/")
            || target_rel == ".zshenv"
            || target_rel.starts_with(".config/zsh/")
            || target_rel.starts_with(".config/ghostty/")
            || target_rel.starts_with(".config/tmux/")
            || target_rel.starts_with(".config/btop/")
    } else {
        target_rel.starts_with(".config/velm/powershell/")
            || (profile == "server" && target_rel.starts_with(".config/ghostty/"))
    }
}

fn walk_source_dir(base: &Path, dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    let mut items: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
    items.sort();
    for p in items {
        if p.is_dir() {
            walk_source_dir(base, &p, out);
        } else if p.is_file() {
            if let Ok(rel) = p.strip_prefix(base) {
                out.push(rel.to_path_buf());
            }
        }
    }
}

fn normalize_newlines(s: &str) -> String {
    s.replace("\r\n", "\n")
}

fn compute_line_preview(
    expected: &str,
    actual: &str,
    max_lines: usize,
) -> (usize, usize, Vec<String>) {
    let exp: Vec<&str> = expected.lines().collect();
    let act: Vec<&str> = actual.lines().collect();

    let mut prefix = 0usize;
    while prefix < exp.len() && prefix < act.len() && exp[prefix] == act[prefix] {
        prefix += 1;
    }
    let mut exp_end = exp.len();
    let mut act_end = act.len();
    while exp_end > prefix && act_end > prefix && exp[exp_end - 1] == act[act_end - 1] {
        exp_end -= 1;
        act_end -= 1;
    }

    let a = &exp[prefix..exp_end];
    let b = &act[prefix..act_end];
    let m = a.len();
    let n = b.len();

    // Fall back to direct span summary only if the changed middle window is huge.
    if m.saturating_mul(n) > 400_000 {
        let mut preview = Vec::new();
        for (idx, line) in a.iter().enumerate() {
            if preview.len() >= max_lines {
                break;
            }
            preview.push(format!("- L{}: {}", prefix + idx + 1, clean_text(line)));
        }
        for (idx, line) in b.iter().enumerate() {
            if preview.len() >= max_lines {
                break;
            }
            preview.push(format!("+ L{}: {}", prefix + idx + 1, clean_text(line)));
        }
        return (n, m, preview);
    }

    let cols = n + 1;
    let mut dp = vec![0u32; (m + 1) * cols];
    for i in (0..m).rev() {
        for j in (0..n).rev() {
            dp[i * cols + j] = if a[i] == b[j] {
                dp[(i + 1) * cols + (j + 1)] + 1
            } else {
                dp[(i + 1) * cols + j].max(dp[i * cols + (j + 1)])
            };
        }
    }

    let mut i = 0usize;
    let mut j = 0usize;
    let mut added = 0usize;
    let mut removed = 0usize;
    let mut preview = Vec::new();

    while i < m || j < n {
        if i < m && j < n && a[i] == b[j] {
            i += 1;
            j += 1;
        } else if i < m && (j == n || dp[(i + 1) * cols + j] >= dp[i * cols + (j + 1)]) {
            removed += 1;
            if preview.len() < max_lines {
                preview.push(format!("- L{}: {}", prefix + i + 1, clean_text(a[i])));
            }
            i += 1;
        } else {
            added += 1;
            if preview.len() < max_lines {
                preview.push(format!("+ L{}: {}", prefix + j + 1, clean_text(b[j])));
            }
            j += 1;
        }
    }
    (added, removed, preview)
}

pub fn collect_diff(paths: &VelmPaths, include_preview: bool) -> Result<DiffReport, String> {
    let source = paths.velm_source();
    if !source.is_dir() {
        return Err(format!(
            "Installed velm source directory is missing: {}",
            source.display()
        ));
    }
    let state = paths.velm_state();
    let default_profile = if cfg!(windows) { "workstation" } else { "server" };
    let profile = read_trimmed_file(&state.join("profile"))
        .unwrap_or_else(|| default_profile.to_string());

    let mut rel_files = Vec::new();
    for top in ["dot_config", "dot_local"] {
        let dir = source.join(top);
        if dir.is_dir() {
            walk_source_dir(&source, &dir, &mut rel_files);
        }
    }

    let mut entries = Vec::new();
    for rel in rel_files {
        let src_rel = rel.to_string_lossy().replace('\\', "/");
        let Some(target_rel) = map_chezmoi_rel(&src_rel) else {
            continue;
        };
        if should_skip_for_platform(&target_rel, &profile) || is_theme_mutated_surface(&target_rel)
        {
            continue;
        }
        let src_path = source.join(&rel);
        let dst_path = paths.home.join(&target_rel);
        let Ok(src_bytes) = fs::read(&src_path) else {
            continue;
        };
        if !dst_path.is_file() {
            entries.push(DiffEntry {
                status: "missing",
                target: target_rel,
                source_rel: src_rel,
                added: 0,
                removed: 0,
                preview: Vec::new(),
            });
            continue;
        }
        let Ok(dst_bytes) = fs::read(&dst_path) else {
            continue;
        };
        let src_norm = normalize_newlines(&String::from_utf8_lossy(&src_bytes));
        let dst_norm = normalize_newlines(&String::from_utf8_lossy(&dst_bytes));
        if src_norm == dst_norm {
            entries.push(DiffEntry {
                status: "clean",
                target: target_rel,
                source_rel: src_rel,
                added: 0,
                removed: 0,
                preview: Vec::new(),
            });
        } else {
            let (added, removed, preview) = compute_line_preview(
                &src_norm,
                &dst_norm,
                if include_preview { 12 } else { 0 },
            );
            entries.push(DiffEntry {
                status: "modified",
                target: target_rel,
                source_rel: src_rel,
                added,
                removed,
                preview,
            });
        }
    }

    let checked = entries.len();
    let clean = entries.iter().filter(|e| e.status == "clean").count();
    let modified = entries.iter().filter(|e| e.status == "modified").count();
    let missing = entries.iter().filter(|e| e.status == "missing").count();

    Ok(DiffReport {
        command: "diff",
        profile: clean_text(&profile),
        summary: DiffSummary {
            checked,
            clean,
            modified,
            missing,
        },
        entries,
    })
}

pub fn render_diff(
    report: &DiffReport,
    format: OutputFormat,
    color: ColorMode,
    show_all: bool,
    stat_only: bool,
    paths: &VelmPaths,
    out: &mut impl Write,
) -> io::Result<()> {
    match format {
        OutputFormat::Json => {
            let s = serde_json::to_string(report).map_err(io::Error::other)?;
            writeln!(out, "{s}")
        }
        OutputFormat::Plain => {
            writeln!(out, "meta\tprofile\t{}", report.profile)?;
            for e in &report.entries {
                if !show_all && e.status == "clean" {
                    continue;
                }
                writeln!(
                    out,
                    "diff\t{}\t{}\t{}\t{}",
                    e.status, e.target, e.added, e.removed
                )?;
            }
            writeln!(
                out,
                "summary\t{}\t{}\t{}\t{}",
                report.summary.checked,
                report.summary.clean,
                report.summary.modified,
                report.summary.missing
            )
        }
        OutputFormat::Human => {
            let r = Renderer::new(OutputFormat::Human, color, paths);
            r.title(out, "diff")?;
            let drifted = report.summary.modified + report.summary.missing;
            if drifted == 0 && !show_all {
                return r.outcome(
                    out,
                    Tone::Success,
                    &format!(
                        "{} Clean · {} managed files match installed source",
                        r.glyphs.ok, report.summary.checked
                    ),
                );
            }
            if show_all {
                let clean_rows: Vec<&DiffEntry> = report
                    .entries
                    .iter()
                    .filter(|e| e.status == "clean")
                    .collect();
                if !clean_rows.is_empty() {
                    r.section(out, "Clean")?;
                    for row in clean_rows {
                        r.row(out, &row.target, "matches source", Tone::Muted)?;
                    }
                }
            }
            let changed: Vec<&DiffEntry> = report
                .entries
                .iter()
                .filter(|e| e.status != "clean")
                .collect();
            if !changed.is_empty() {
                r.section(out, "Drift")?;
                for row in changed {
                    if row.status == "missing" {
                        r.attention(out, false, &row.target, "managed file is missing from HOME")?;
                    } else {
                        r.attention(
                            out,
                            false,
                            &row.target,
                            &format!("modified (+{} / -{} lines)", row.added, row.removed),
                        )?;
                        if !stat_only {
                            for line in &row.preview {
                                let tone = if line.starts_with('+') {
                                    Tone::Success
                                } else {
                                    Tone::Danger
                                };
                                writeln!(out, "      {}", r.style(tone, line))?;
                            }
                        }
                    }
                }
            }
            if drifted > 0 {
                r.outcome(
                    out,
                    Tone::Warning,
                    &format!(
                        "{} checked · {} modified · {} missing",
                        report.summary.checked, report.summary.modified, report.summary.missing
                    ),
                )?;
                r.hint(
                    out,
                    "Move personal tweaks into ~/.config/velm/local.* or run `velm update`",
                )
            } else {
                r.outcome(
                    out,
                    Tone::Success,
                    &format!("{} checked · clean", report.summary.checked),
                )
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chezmoi_path_mapping_and_exclusions_work() {
        assert_eq!(
            map_chezmoi_rel("dot_config/tmux/tmux.conf").as_deref(),
            Some(".config/tmux/tmux.conf")
        );
        assert_eq!(
            map_chezmoi_rel("dot_local/bin/executable_velm").as_deref(),
            Some(".local/bin/velm")
        );
        assert_eq!(map_chezmoi_rel("dot_config/ghostty/config.tmpl"), None);
        assert!(is_theme_mutated_surface(".config/oh-my-posh/velm.omp.json"));
        assert!(is_theme_mutated_surface(".config/velm/generated/tmux.theme"));
        assert!(!is_theme_mutated_surface(".config/tmux/tmux.conf"));
    }

    #[test]
    fn lcs_diff_tracks_single_line_insertion_accurately() {
        let before = "a
b
c
d
";
        let after = "header
a
b
c
d
";
        let (added, removed, preview) = compute_line_preview(before, after, 12);
        assert_eq!((added, removed), (1, 0));
        assert_eq!(preview, vec!["+ L1: header"]);
    }
}
