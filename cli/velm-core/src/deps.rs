use std::collections::HashMap;
use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;

use serde::Serialize;

use crate::doctor::probe_tool_version;
use crate::paths::{find_on_path, read_trimmed_file, VelmPaths};
use crate::ui::{clean_text, ColorMode, OutputFormat, Renderer, Tone};

#[derive(Debug, Clone, Serialize)]
pub struct DependencyItem {
    pub id: String,
    pub status: &'static str,
    pub category: &'static str,
    pub label: String,
    pub installed: String,
    pub pinned: String,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct DepsSummary {
    pub dependencies: usize,
    pub mismatch: usize,
    pub pending: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct DepsStatusReport {
    pub command: &'static str,
    pub action: &'static str,
    pub profile: String,
    pub summary: DepsSummary,
    pub dependencies: Vec<DependencyItem>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DepsSyncReport {
    pub command: &'static str,
    pub action: &'static str,
    pub profile: String,
    pub dry_run: bool,
    pub status: &'static str,
}

pub fn load_versions_env(source: &Path) -> Result<HashMap<String, String>, String> {
    let manifest = source.join("versions.env");
    let raw = fs::read_to_string(&manifest)
        .map_err(|_| "Installed dependency manifest is missing.".to_string())?;
    let mut map = HashMap::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = trimmed.split_once('=') {
            let key = k.trim();
            if !key.is_empty()
                && key
                    .bytes()
                    .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
            {
                map.insert(key.to_string(), v.trim().to_string());
            }
        }
    }
    Ok(map)
}

fn version_equal(actual: &str, pinned: &str) -> bool {
    let a = actual.trim_start_matches(['v', 'V']);
    let p = pinned.trim_start_matches(['v', 'V']);
    !a.is_empty() && a == p
}

pub fn collect_deps_status(paths: &VelmPaths) -> Result<DepsStatusReport, String> {
    let source = paths.velm_source();
    let state = paths.velm_state();
    let versions = load_versions_env(&source)?;
    let default_profile = if cfg!(windows) { "workstation" } else { "server" };
    let profile = read_trimmed_file(&state.join("profile"))
        .unwrap_or_else(|| default_profile.to_string());
    let no_font = read_trimmed_file(&state.join("no-font")).as_deref() == Some("1");
    let pending = state.join("deps-pending").is_file();

    let mut deps: Vec<DependencyItem> = Vec::new();
    if profile != "minimal" {
        let tool_specs = [
            ("oh_my_posh", "Oh My Posh", "oh-my-posh", "OH_MY_POSH_VERSION"),
            ("atuin", "Atuin", "atuin", "ATUIN_VERSION"),
            ("fzf", "fzf", "fzf", "FZF_VERSION"),
            ("zoxide", "zoxide", "zoxide", "ZOXIDE_VERSION"),
            ("chezmoi", "chezmoi", "chezmoi", "CHEZMOI_VERSION"),
        ];

        let versions_ref = &versions;
        let plugin_root = paths.data_root.join("velm").join("zsh-plugins");

        let (tool_items, plugin_items) = thread::scope(|scope| {
            let t_handles: Vec<_> = tool_specs
                .iter()
                .map(|&(id, label, cmd, var)| {
                    let want = versions_ref.get(var).cloned().unwrap_or_default();
                    scope.spawn(move || {
                        let actual = find_on_path(cmd)
                            .map(|b| probe_tool_version(&b))
                            .unwrap_or_default();
                        if !actual.is_empty() && version_equal(&actual, &want) {
                            DependencyItem {
                                id: id.to_string(),
                                status: "match",
                                category: "Tools",
                                label: label.to_string(),
                                installed: clean_text(&actual),
                                pinned: clean_text(&want),
                                detail: String::new(),
                            }
                        } else {
                            let inst = if actual.is_empty() {
                                "missing".to_string()
                            } else {
                                clean_text(&actual)
                            };
                            let detail = format!("installed {inst} · pinned {}", clean_text(&want));
                            DependencyItem {
                                id: id.to_string(),
                                status: "mismatch",
                                category: "Tools",
                                label: label.to_string(),
                                installed: inst,
                                pinned: clean_text(&want),
                                detail,
                            }
                        }
                    })
                })
                .collect();

            #[cfg(not(windows))]
            let p_handles: Vec<_> = {
                let plugin_specs = [
                    (
                        "zsh_autosuggestions",
                        "zsh-autosuggestions",
                        "zsh-autosuggestions",
                        "ZSH_AUTOSUGGESTIONS_SHA",
                        "ZSH_AUTOSUGGESTIONS_REF",
                    ),
                    (
                        "zsh_completions",
                        "zsh-completions",
                        "zsh-completions",
                        "ZSH_COMPLETIONS_SHA",
                        "ZSH_COMPLETIONS_REF",
                    ),
                    ("fzf_tab", "fzf-tab", "fzf-tab", "FZF_TAB_SHA", "FZF_TAB_REF"),
                    (
                        "zsh_syntax_highlighting",
                        "syntax-highlighting",
                        "zsh-syntax-highlighting",
                        "ZSH_SYNTAX_HIGHLIGHTING_SHA",
                        "ZSH_SYNTAX_HIGHLIGHTING_REF",
                    ),
                ];
                plugin_specs
                    .iter()
                    .map(|&(id, label, dir_name, sha_var, ref_var)| {
                        let want_sha = versions_ref.get(sha_var).cloned().unwrap_or_default();
                        let want_ref = versions_ref.get(ref_var).cloned().unwrap_or_default();
                        let dir = plugin_root.join(dir_name);
                        scope.spawn(move || {
                            if !want_sha.is_empty() {
                                let head = Command::new("git")
                                    .arg("-C")
                                    .arg(&dir)
                                    .args(["rev-parse", "HEAD"])
                                    .output()
                                    .ok()
                                    .filter(|o| o.status.success())
                                    .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
                                    .unwrap_or_default();
                                let want_short: String = want_sha.chars().take(12).collect();
                                if !head.is_empty() && head.starts_with(&want_sha) {
                                    let inst_short: String = head.chars().take(12).collect();
                                    DependencyItem {
                                        id: id.to_string(),
                                        status: "match",
                                        category: "Plugins",
                                        label: label.to_string(),
                                        installed: inst_short,
                                        pinned: want_short,
                                        detail: String::new(),
                                    }
                                } else {
                                    let inst = if head.is_empty() {
                                        "missing".to_string()
                                    } else {
                                        head.chars().take(12).collect()
                                    };
                                    let detail =
                                        format!("installed {inst} · pinned {want_short}");
                                    DependencyItem {
                                        id: id.to_string(),
                                        status: "mismatch",
                                        category: "Plugins",
                                        label: label.to_string(),
                                        installed: inst,
                                        pinned: want_short,
                                        detail,
                                    }
                                }
                            } else {
                                let tag = Command::new("git")
                                    .arg("-C")
                                    .arg(&dir)
                                    .args(["describe", "--tags", "--exact-match"])
                                    .output()
                                    .ok()
                                    .filter(|o| o.status.success())
                                    .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
                                    .unwrap_or_default();
                                if tag == want_ref && !want_ref.is_empty() {
                                    DependencyItem {
                                        id: id.to_string(),
                                        status: "match",
                                        category: "Plugins",
                                        label: label.to_string(),
                                        installed: clean_text(&tag),
                                        pinned: clean_text(&want_ref),
                                        detail: String::new(),
                                    }
                                } else {
                                    let inst = if tag.is_empty() {
                                        "missing".to_string()
                                    } else {
                                        clean_text(&tag)
                                    };
                                    let detail = format!(
                                        "installed {inst} · pinned {}",
                                        clean_text(&want_ref)
                                    );
                                    DependencyItem {
                                        id: id.to_string(),
                                        status: "mismatch",
                                        category: "Plugins",
                                        label: label.to_string(),
                                        installed: inst,
                                        pinned: clean_text(&want_ref),
                                        detail,
                                    }
                                }
                            }
                        })
                    })
                    .collect()
            };
            #[cfg(windows)]
            let p_handles: Vec<std::thread::ScopedJoinHandle<'_, DependencyItem>> = {
                let _ = &plugin_root;
                Vec::new()
            };

            (
                t_handles
                    .into_iter()
                    .filter_map(|h| h.join().ok())
                    .collect::<Vec<_>>(),
                p_handles
                    .into_iter()
                    .filter_map(|h| h.join().ok())
                    .collect::<Vec<_>>(),
            )
        });

        deps.extend(tool_items);

        if let Some(want_velm) = versions.get("VELM_BIN_VERSION").filter(|v| !v.is_empty()) {
            let native_path = if cfg!(windows) {
                paths.home.join(".local").join("bin").join("velm.exe")
            } else {
                paths.home.join(".local").join("libexec").join("velm").join("velm")
            };
            let actual = if native_path.is_file() {
                probe_tool_version(&native_path)
            } else {
                String::new()
            };
            if !actual.is_empty() && version_equal(&actual, want_velm) {
                deps.push(DependencyItem {
                    id: "velm_bin".to_string(),
                    status: "match",
                    category: "Tools",
                    label: "velm binary".to_string(),
                    installed: clean_text(&actual),
                    pinned: clean_text(want_velm),
                    detail: String::new(),
                });
            } else {
                let inst = if actual.is_empty() {
                    "missing".to_string()
                } else {
                    clean_text(&actual)
                };
                deps.push(DependencyItem {
                    id: "velm_bin".to_string(),
                    status: "mismatch",
                    category: "Tools",
                    label: "velm binary".to_string(),
                    installed: inst.clone(),
                    pinned: clean_text(want_velm),
                    detail: format!("installed {inst} · pinned {}", clean_text(want_velm)),
                });
            }
        }

        deps.extend(plugin_items);

        if profile == "workstation" && !no_font {
            let want = versions
                .get("NERD_FONTS_VERSION")
                .cloned()
                .unwrap_or_default();
            let font_version = read_trimmed_file(&state.join("fonts").join("version"))
                .unwrap_or_else(|| "missing".to_string());
            let font_count = count_installed_fonts(&state);
            if font_version == want && font_count == 4 {
                deps.push(DependencyItem {
                    id: "nerd_fonts".to_string(),
                    status: "match",
                    category: "Font",
                    label: "Monaspice Neon NF".to_string(),
                    installed: format!("{font_version} · 4 faces"),
                    pinned: format!("{want} · 4 faces"),
                    detail: String::new(),
                });
            } else {
                deps.push(DependencyItem {
                    id: "nerd_fonts".to_string(),
                    status: "mismatch",
                    category: "Font",
                    label: "Monaspice Neon NF".to_string(),
                    installed: format!("{font_version} · {font_count} faces"),
                    pinned: format!("{want} · 4 faces"),
                    detail: format!(
                        "installed {font_version} · {font_count}/4 faces · pinned {want}"
                    ),
                });
            }
        }
    }

    let mismatch = deps.iter().filter(|d| d.status != "match").count();
    Ok(DepsStatusReport {
        command: "dependencies",
        action: "status",
        profile: clean_text(&profile),
        summary: DepsSummary {
            dependencies: deps.len(),
            mismatch,
            pending: if profile == "minimal" { false } else { pending },
        },
        dependencies: deps,
    })
}

fn count_installed_fonts(state: &Path) -> usize {
    #[cfg(windows)]
    {
        let manifest = state.join("fonts").join("current.json");
        let Ok(raw) = fs::read_to_string(manifest) else {
            return 0;
        };
        let Ok(arr) = serde_json::from_str::<Vec<serde_json::Value>>(&raw) else {
            return 0;
        };
        arr.into_iter()
            .filter(|rec| {
                rec.get("path")
                    .and_then(|v| v.as_str())
                    .is_some_and(|p| Path::new(p).is_file())
            })
            .count()
    }
    #[cfg(not(windows))]
    {
        let manifest = state.join("fonts").join("current");
        let Ok(raw) = fs::read_to_string(manifest) else {
            return 0;
        };
        raw.lines().filter(|l| !l.trim().is_empty()).count()
    }
}

pub fn run_deps_sync(
    paths: &VelmPaths,
    dry_run: bool,
    quiet: bool,
    stream_live: bool,
) -> Result<DepsSyncReport, String> {
    let source = paths.velm_source();
    let state = paths.velm_state();
    let _ = load_versions_env(&source)?;
    let default_profile = if cfg!(windows) { "workstation" } else { "server" };
    let profile = read_trimmed_file(&state.join("profile"))
        .unwrap_or_else(|| default_profile.to_string());
    let no_font = read_trimmed_file(&state.join("no-font")).as_deref() == Some("1");
    let no_terminal_config =
        read_trimmed_file(&state.join("no-terminal-config")).as_deref() == Some("1");

    #[cfg(not(windows))]
    {
        let _ = no_terminal_config;
        let run_step = |script: &Path, extra_env: &[(&str, &str)]| -> Result<(), String> {
            let mut cmd = Command::new("bash");
            cmd.arg(script)
                .env("PROFILE", &profile)
                .env("NO_FONT", if no_font { "1" } else { "0" });
            if dry_run {
                cmd.env("DRY_RUN", "1");
            }
            for &(k, v) in extra_env {
                cmd.env(k, v);
            }
            if quiet {
                cmd.stdout(Stdio::null());
            } else if stream_live {
                let status = cmd
                    .status()
                    .map_err(|e| format!("Failed to run {}: {e}", script.display()))?;
                if !status.success() {
                    return Err(format!("{} failed with status {status}", script.display()));
                }
                return Ok(());
            } else {
                // Route child stdout to stderr so stdout stays strictly clean for plain/json!
                let out = cmd.output().map_err(|e| format!("Failed to run {}: {e}", script.display()))?;
                let _ = io::stderr().write_all(&out.stdout);
                let _ = io::stderr().write_all(&out.stderr);
                if !out.status.success() {
                    return Err(format!("{} failed with status {}", script.display(), out.status));
                }
                return Ok(());
            }
            let status = cmd
                .status()
                .map_err(|e| format!("Failed to run {}: {e}", script.display()))?;
            if !status.success() {
                return Err(format!("{} failed with status {status}", script.display()));
            }
            Ok(())
        };

        run_step(&source.join("scripts").join("install-tools-unix.sh"), &[])?;
        if profile != "minimal" {
            run_step(
                &source.join("scripts").join("build-zsh-plugins.sh"),
                &[("SYNC_PLUGINS", "1")],
            )?;
        }
        if !dry_run {
            let _ = fs::remove_file(state.join("deps-pending"));
            if let Some(doc) = find_on_path("velm-doctor") {
                let _ = Command::new(doc).args(["--quick", "--quiet"]).output();
            }
        }
    }

    #[cfg(windows)]
    {
        let pwsh = find_on_path("pwsh").ok_or_else(|| "pwsh is required for sync.".to_string())?;
        let mut cmd = Command::new(pwsh);
        cmd.args(["-NoLogo", "-NoProfile", "-File"])
            .arg(source.join("install.ps1"))
            .args(["-Profile", &profile, "-Force"]);
        if dry_run {
            cmd.arg("-DryRun");
        }
        if no_font {
            cmd.arg("-NoFont");
        }
        if no_terminal_config {
            cmd.arg("-NoTerminalConfig");
        }
        if quiet {
            cmd.stdout(Stdio::null());
            let status = cmd.status().map_err(|e| e.to_string())?;
            if !status.success() {
                return Err(format!("install.ps1 failed with status {status}"));
            }
        } else if stream_live {
            let status = cmd.status().map_err(|e| e.to_string())?;
            if !status.success() {
                return Err(format!("install.ps1 failed with status {status}"));
            }
        } else {
            let out = cmd.output().map_err(|e| e.to_string())?;
            let _ = io::stderr().write_all(&out.stdout);
            let _ = io::stderr().write_all(&out.stderr);
            if !out.status.success() {
                return Err(format!("install.ps1 failed with status {}", out.status));
            }
        }
        if !dry_run {
            let _ = fs::remove_file(state.join("deps-pending"));
        }
    }

    Ok(DepsSyncReport {
        command: "dependencies",
        action: "sync",
        profile: clean_text(&profile),
        dry_run,
        status: if dry_run { "dry-run" } else { "ok" },
    })
}

pub fn render_deps_status(
    report: &DepsStatusReport,
    format: OutputFormat,
    color: ColorMode,
    verbose: bool,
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
            for d in &report.dependencies {
                writeln!(
                    out,
                    "dependency\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                    d.status, d.id, d.category, d.label, d.installed, d.pinned, d.detail
                )?;
            }
            if report.summary.pending {
                writeln!(out, "state\tpending\tdependency manifest changed")?;
            }
            writeln!(
                out,
                "summary\t{}\t{}\t{}",
                report.summary.dependencies,
                report.summary.mismatch,
                u8::from(report.summary.pending)
            )
        }
        OutputFormat::Human => {
            let r = Renderer::new(OutputFormat::Human, color, paths);
            r.title(out, "dependencies")?;
            if report.profile == "minimal" {
                return r.outcome(
                    out,
                    Tone::Text,
                    "Minimal profile · optional managed dependencies are intentionally omitted",
                );
            }
            if report.summary.mismatch == 0 && !report.summary.pending && !verbose {
                return r.outcome(
                    out,
                    Tone::Success,
                    &format!("Up to date · {} dependencies", report.summary.dependencies),
                );
            }
            if verbose {
                for cat in ["Tools", "Plugins", "Font"] {
                    let rows: Vec<&DependencyItem> = report
                        .dependencies
                        .iter()
                        .filter(|d| d.status == "match" && d.category == cat)
                        .collect();
                    if !rows.is_empty() {
                        r.section(out, cat)?;
                        for row in rows {
                            r.row(out, &row.label, &row.installed, Tone::Text)?;
                        }
                    }
                }
            }
            let attention = report.summary.mismatch + usize::from(report.summary.pending);
            if attention > 0 {
                r.section(out, "Attention")?;
                for row in report
                    .dependencies
                    .iter()
                    .filter(|d| d.status == "mismatch")
                {
                    r.attention(out, false, &row.label, &row.detail)?;
                }
                if report.summary.pending {
                    r.attention(
                        out,
                        false,
                        "Dependencies",
                        "source changed dependency pins; run velm deps sync",
                    )?;
                }
            }
            r.outcome(
                out,
                Tone::Warning,
                &format!(
                    "{} dependencies · {attention} need attention",
                    report.summary.dependencies
                ),
            )
        }
    }
}

pub fn render_deps_sync(
    report: &DepsSyncReport,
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
        OutputFormat::Plain => writeln!(
            out,
            "sync\t{}\t{}\t{}",
            report.status,
            report.profile,
            u8::from(report.dry_run)
        ),
        OutputFormat::Human => {
            let r = Renderer::new(OutputFormat::Human, color, paths);
            r.title(out, "dependencies")?;
            if report.dry_run {
                r.outcome(
                    out,
                    Tone::Accent,
                    "Dry run complete · no dependency changes applied",
                )
            } else {
                r.outcome(
                    out,
                    Tone::Success,
                    "Dependencies synchronized to the installed source",
                )
            }
        }
    }
}
