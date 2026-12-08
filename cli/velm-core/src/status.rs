use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::thread;

use serde::{Deserialize, Serialize};

use crate::context::{resolve_context, ContextReport};
use crate::diff::collect_diff;
use crate::paths::{read_trimmed_file, VelmPaths};
use crate::ui::{clean_text, ColorMode, OutputFormat, Renderer, Tone};
use crate::version::{collect_version, VersionReport};

#[derive(Debug, Deserialize)]
struct ThemeMeta {
    label: Option<String>,
    appearance: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ThemeSummary {
    pub name: String,
    pub label: String,
    pub appearance: String,
    pub local: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct SafetySummary {
    pub restore_point: bool,
    pub deps_pending: bool,
    pub transaction_backups: usize,
    pub manual_backups: usize,
    pub drifted_files: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct StatusReport {
    pub command: &'static str,
    pub platform: &'static str,
    pub arch: &'static str,
    pub version: VersionReport,
    pub theme: ThemeSummary,
    pub safety: SafetySummary,
    pub context: Option<ContextReport>,
}

pub fn collect_status(paths: &VelmPaths, cwd: &Path) -> StatusReport {
    let version = collect_version(paths);
    let state = paths.velm_state();

    let theme = collect_theme_summary(paths, &state);
    let restore_point = state.join("original-backup").is_file();
    let deps_pending = state.join("deps-pending").is_file();
    let tx_count = count_entries(&state.join("backups").join("transactions"), "install-", true);
    let manual_count = count_entries(&state.join("backups").join("manual"), "manual-", false);
    let (drifted_files, context) = thread::scope(|scope| {
        let h_diff = scope.spawn(|| {
            collect_diff(paths, false)
                .map(|d| d.summary.modified + d.summary.missing)
                .unwrap_or(0)
        });
        let h_ctx = scope.spawn(|| resolve_context(cwd, false).ok());
        (
            h_diff.join().unwrap_or(0),
            h_ctx.join().ok().flatten(),
        )
    });

    StatusReport {
        command: "status",
        platform: std::env::consts::OS,
        arch: std::env::consts::ARCH,
        version,
        theme,
        safety: SafetySummary {
            restore_point,
            deps_pending,
            transaction_backups: tx_count,
            manual_backups: manual_count,
            drifted_files,
        },
        context,
    }
}

fn collect_theme_summary(paths: &VelmPaths, state: &Path) -> ThemeSummary {
    let name = read_trimmed_file(&state.join("theme"))
        .unwrap_or_else(|| "obsidian-slate".to_string());
    let local_file = paths.velm_local_themes().join(format!("{name}.json"));
    let managed_file = paths.velm_themes().join(format!("{name}.json"));
    let (file, local) = if local_file.is_file() {
        (Some(local_file), true)
    } else if managed_file.is_file() {
        (Some(managed_file), false)
    } else {
        (None, false)
    };

    let mut label = name.clone();
    let mut appearance = "dark".to_string();
    if let Some(f) = file {
        if let Ok(raw) = fs::read_to_string(f) {
            if let Ok(meta) = serde_json::from_str::<ThemeMeta>(&raw) {
                if let Some(l) = meta.label {
                    label = clean_text(&l);
                }
                if let Some(a) = meta.appearance {
                    appearance = clean_text(&a);
                }
            }
        }
    }

    ThemeSummary {
        name: clean_text(&name),
        label,
        appearance,
        local,
    }
}

fn count_entries(dir: &Path, prefix: &str, dirs_only: bool) -> usize {
    let Ok(rd) = fs::read_dir(dir) else {
        return 0;
    };
    rd.flatten()
        .filter(|entry| {
            let name_ok = entry
                .file_name()
                .to_str()
                .is_some_and(|n| n.starts_with(prefix));
            if !name_ok {
                return false;
            }
            match entry.file_type() {
                Ok(ft) => {
                    if dirs_only {
                        ft.is_dir()
                    } else {
                        ft.is_file()
                    }
                }
                Err(_) => false,
            }
        })
        .count()
}

pub fn render_status(
    report: &StatusReport,
    format: OutputFormat,
    color: ColorMode,
    paths: &VelmPaths,
    out: &mut impl Write,
) -> io::Result<()> {
    match format {
        OutputFormat::Json => {
            let s = serde_json::to_string(report).map_err(io::Error::other)?;
            writeln!(out, "{s}")
        }
        OutputFormat::Plain => {
            writeln!(
                out,
                "status\tenv\t{}\t{}\t{}\t{}",
                report.platform, report.arch, report.version.profile, report.version.release
            )?;
            writeln!(
                out,
                "status\ttheme\t{}\t{}\t{}",
                report.theme.name, report.theme.appearance, report.theme.local
            )?;
            writeln!(
                out,
                "status\tsafety\t{}\t{}\t{}\t{}",
                report.safety.restore_point,
                report.safety.deps_pending,
                report.safety.transaction_backups,
                report.safety.manual_backups
            )?;
            if let Some(ctx) = &report.context {
                writeln!(
                    out,
                    "status\tcontext\t{}\t{}\t{}",
                    ctx.repository.name.as_deref().unwrap_or(""),
                    ctx.prompt.state,
                    ctx.prompt.text
                )?;
            }
            Ok(())
        }
        OutputFormat::Human => {
            let r = Renderer::new(OutputFormat::Human, color, paths);
            r.title(out, "status")?;
            r.meta(
                out,
                &format!(
                    "{} · {} {}",
                    report.version.profile, report.platform, report.arch
                ),
            )?;

            r.section(out, "Workbench")?;
            let ver_label = match (
                report.version.release.is_empty(),
                report.version.revision.is_empty(),
            ) {
                (false, false) => format!(
                    "{} ({})",
                    report.version.release,
                    report.version.revision.chars().take(12).collect::<String>()
                ),
                (false, true) => report.version.release.clone(),
                (true, false) => report.version.revision.chars().take(12).collect(),
                (true, true) => "uninstalled".to_string(),
            };
            r.row(out, "Release", &ver_label, Tone::Accent)?;
            r.row(out, "Engine", &format!("native {}", env!("CARGO_PKG_VERSION")), Tone::Muted)?;
            let origin = if report.theme.local { " · local" } else { "" };
            r.row(
                out,
                "Theme",
                &format!(
                    "{} ({}{origin})",
                    report.theme.name, report.theme.appearance
                ),
                Tone::Text,
            )?;
            if report.safety.deps_pending {
                r.attention(
                    out,
                    false,
                    "Dependencies",
                    "manifest changed; run velm deps sync",
                )?;
            } else {
                r.row(
                    out,
                    "Dependencies",
                    &format!("{} synchronized", r.glyphs.ok),
                    Tone::Success,
                )?;
            }
            let backup_text = format!(
                "{} tx · {} manual",
                report.safety.transaction_backups, report.safety.manual_backups
            );
            if report.safety.drifted_files > 0 {
                r.attention(
                    out,
                    false,
                    "Drift",
                    &format!("{} file(s) differ from source", report.safety.drifted_files),
                )?;
            } else {
                r.row(out, "Drift", &format!("{} clean", r.glyphs.ok), Tone::Success)?;
            }
            r.row(out, "Backups", &backup_text, Tone::Muted)?;

            if let Some(ctx) = &report.context {
                if ctx.repository.name.is_some() || !ctx.toolchains.is_empty() {
                    r.section(out, "Workspace")?;
                    if let Some(repo) = &ctx.repository.name {
                        let branch = ctx
                            .repository
                            .branch
                            .as_deref()
                            .or(ctx.repository.commit.as_deref())
                            .unwrap_or("detached");
                        r.row(out, "Repository", &format!("{repo} · {branch}"), Tone::Accent)?;
                    }
                    if !ctx.prompt.text.is_empty() {
                        let tone = if ctx.prompt.state == "warning" {
                            Tone::Warning
                        } else {
                            Tone::Success
                        };
                        let glyph = if ctx.prompt.state == "warning" {
                            r.glyphs.warn
                        } else {
                            r.glyphs.ok
                        };
                        r.row(
                            out,
                            "Runtimes",
                            &format!("{glyph} {}", ctx.prompt.text),
                            tone,
                        )?;
                    }
                }
            }

            if report.safety.deps_pending {
                writeln!(out)?;
                r.hint(out, "velm deps sync")?;
            } else if report
                .context
                .as_ref()
                .is_some_and(|c| c.prompt.state == "warning")
            {
                writeln!(out)?;
                r.hint(out, "velm context")?;
            }
            Ok(())
        }
    }
}
