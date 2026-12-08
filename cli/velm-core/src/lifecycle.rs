#[cfg(windows)]
use std::env;
use std::fs;
use std::io::{self, IsTerminal, Write};
use std::path::Path;
use std::process::{Command, Stdio};

use serde::Serialize;

use crate::diff::collect_diff;
use crate::doctor::run_doctor;
use crate::paths::{find_on_path, read_trimmed_file, VelmPaths};
use crate::theme::{apply_theme, atomic_write};
use crate::ui::{clean_text, ColorMode, OutputFormat, Renderer, Tone};

#[derive(Debug, Clone)]
pub struct UpdateOpts {
    pub check_only: bool,
    pub force: bool,
    pub remote: Option<String>,
    pub branch: Option<String>,
    pub format: OutputFormat,
    pub color: ColorMode,
    pub quiet: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct UpdateReport {
    pub command: &'static str,
    pub action: &'static str,
    pub status: &'static str,
    pub remote: String,
    pub branch: String,
    pub current: String,
    pub latest: String,
    pub commit_count: u64,
    pub dependencies_changed: bool,
}

#[derive(Debug, Clone)]
pub struct RollbackOpts {
    pub yes: bool,
    pub dry_run: bool,
    pub format: OutputFormat,
    pub color: ColorMode,
    pub quiet: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct RollbackReport {
    pub command: &'static str,
    pub status: &'static str,
    pub current: String,
    pub target: String,
    pub dependencies_changed: bool,
}

fn short_ref(rev: &str) -> String {
    rev.chars().take(12).collect()
}

fn git_capture(source: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(source)
        .args(args)
        .output()
        .ok()?;
    if out.status.success() {
        Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
    } else {
        None
    }
}

fn git_ok(source: &Path, args: &[&str]) -> bool {
    Command::new("git")
        .arg("-C")
        .arg(source)
        .args(args)
        .output()
        .is_ok_and(|o| o.status.success())
}

fn run_progress(cmd: &mut Command, quiet: bool) -> Result<(), String> {
    if quiet {
        cmd.stdout(Stdio::null());
        let status = cmd.status().map_err(|e| e.to_string())?;
        if status.success() {
            Ok(())
        } else {
            Err(format!("Command failed with status {status}"))
        }
    } else {
        let out = cmd.output().map_err(|e| e.to_string())?;
        let _ = io::stderr().write_all(&out.stdout);
        let _ = io::stderr().write_all(&out.stderr);
        if out.status.success() {
            Ok(())
        } else {
            Err(format!("Command failed with status {}", out.status))
        }
    }
}

fn apply_managed_revision(
    paths: &VelmPaths,
    profile: &str,
    no_terminal_config: bool,
    quiet: bool,
) -> Result<(), String> {
    let source = paths.velm_source();
    let config = paths.velm_config().join("chezmoi.toml");
    let state = paths.velm_state();

    #[cfg(not(windows))]
    {
        let smoke = source.join("tests").join("smoke.sh");
        let mut cmd = Command::new("bash");
        cmd.arg(&smoke).arg("--source-only");
        run_progress(&mut cmd, quiet)?;
    }
    #[cfg(windows)]
    {
        let smoke = source.join("tests").join("smoke.ps1");
        let mut cmd = Command::new("pwsh");
        cmd.args(["-NoLogo", "-NoProfile", "-File"]).arg(&smoke);
        run_progress(&mut cmd, quiet)?;
    }

    let chezmoi_bin = {
        let local_exe = paths
            .home
            .join(".local")
            .join("bin")
            .join(if cfg!(windows) { "chezmoi.exe" } else { "chezmoi" });
        if local_exe.is_file() {
            local_exe
        } else {
            find_on_path("chezmoi").ok_or_else(|| "chezmoi is missing from PATH.".to_string())?
        }
    };
    let mut chez = Command::new(&chezmoi_bin);
    chez.arg("--source")
        .arg(&source)
        .arg("--config")
        .arg(&config)
        .args(["apply", "--force"]);
    run_progress(&mut chez, quiet)?;

    #[cfg(not(windows))]
    {
        let _ = no_terminal_config;
        let plugin_script = source.join("scripts").join("build-zsh-plugins.sh");
        let mut cmd = Command::new("bash");
        cmd.arg(&plugin_script)
            .env("PROFILE", profile)
            .env("SYNC_PLUGINS", "0");
        run_progress(&mut cmd, quiet)?;
    }
    #[cfg(windows)]
    {
        if profile == "workstation" && !no_terminal_config {
            if let Some(lad) = env::var_os("LOCALAPPDATA") {
                let frag_dir = Path::new(&lad)
                    .join("Microsoft")
                    .join("Windows Terminal")
                    .join("Fragments")
                    .join("velm");
                let _ = fs::create_dir_all(&frag_dir);
                let src_json = source
                    .join("dot_config")
                    .join("windows-terminal")
                    .join("velm.json");
                let _ = fs::copy(&src_json, frag_dir.join("velm.json"));
                let src_png = source
                    .join("dot_config")
                    .join("windows-terminal")
                    .join("velm.png");
                if src_png.is_file() {
                    let _ = fs::copy(&src_png, frag_dir.join("velm.png"));
                }
            }
        }
    }

    if let Some(saved_theme) = read_trimmed_file(&state.join("theme")) {
        let _ = apply_theme(paths, &saved_theme, false);
    }

    if let Some(doc_bin) = find_on_path("velm-doctor") {
        let ok = Command::new(doc_bin)
            .args(["--quick", "--quiet"])
            .output()
            .is_ok_and(|o| o.status.success());
        if !ok {
            return Err("velm-doctor verification failed".to_string());
        }
    } else {
        let report = run_doctor(paths, true);
        if report.summary.failure > 0 {
            return Err("velm doctor verification failed".to_string());
        }
    }

    Ok(())
}

fn restore_managed_revision(
    paths: &VelmPaths,
    rev: &str,
    profile: &str,
    no_terminal_config: bool,
) {
    let source = paths.velm_source();
    let config = paths.velm_config().join("chezmoi.toml");
    let state = paths.velm_state();

    let _ = Command::new("git")
        .arg("-C")
        .arg(&source)
        .args(["reset", "--hard", rev])
        .output();

    let chezmoi_bin = {
        let local_exe = paths
            .home
            .join(".local")
            .join("bin")
            .join(if cfg!(windows) { "chezmoi.exe" } else { "chezmoi" });
        if local_exe.is_file() {
            Some(local_exe)
        } else {
            find_on_path("chezmoi")
        }
    };
    if let Some(bin) = chezmoi_bin {
        let _ = Command::new(bin)
            .arg("--source")
            .arg(&source)
            .arg("--config")
            .arg(&config)
            .args(["apply", "--force"])
            .output();
    }

    #[cfg(not(windows))]
    {
        let _ = no_terminal_config;
        let _ = Command::new("bash")
            .arg(source.join("scripts").join("build-zsh-plugins.sh"))
            .env("PROFILE", profile)
            .env("SYNC_PLUGINS", "0")
            .output();
    }
    #[cfg(windows)]
    {
        if profile == "workstation" && !no_terminal_config {
            if let Some(lad) = env::var_os("LOCALAPPDATA") {
                let frag_dir = Path::new(&lad)
                    .join("Microsoft")
                    .join("Windows Terminal")
                    .join("Fragments")
                    .join("velm");
                let _ = fs::create_dir_all(&frag_dir);
                let _ = fs::copy(
                    source.join("dot_config").join("windows-terminal").join("velm.json"),
                    frag_dir.join("velm.json"),
                );
            }
        }
    }

    if let Some(saved_theme) = read_trimmed_file(&state.join("theme")) {
        let _ = apply_theme(paths, &saved_theme, false);
    }
}

pub fn run_update(
    paths: &VelmPaths,
    opts: &UpdateOpts,
    out: &mut impl Write,
) -> Result<(), (u8, String)> {
    let source = paths.velm_source();
    let state = paths.velm_state();
    let default_profile = if cfg!(windows) { "workstation" } else { "server" };
    let profile = read_trimmed_file(&state.join("profile"))
        .unwrap_or_else(|| default_profile.to_string());
    let no_terminal_config =
        read_trimmed_file(&state.join("no-terminal-config")).as_deref() == Some("1");

    if !source.join(".git").exists() {
        return Err((
            2,
            "No Git-backed source is installed. Reinstall once from your GitHub clone; future velm update runs will then use that remote.".to_string(),
        ));
    }
    let dirty = git_capture(&source, &["status", "--porcelain"]).unwrap_or_default();
    if !dirty.is_empty() {
        return Err((
            2,
            "Installed source has local changes; refusing to overwrite them.".to_string(),
        ));
    }

    let current_branch = git_capture(&source, &["symbolic-ref", "--quiet", "--short", "HEAD"])
        .unwrap_or_default();
    let upstream = git_capture(
        &source,
        &["rev-parse", "--abbrev-ref", "--symbolic-full-name", "@{u}"],
    )
    .unwrap_or_default();

    let remote = if let Some(r) = &opts.remote {
        r.clone()
    } else if let Some((rem, _)) = upstream.split_once('/') {
        rem.to_string()
    } else {
        "origin".to_string()
    };

    let branch = if let Some(b) = &opts.branch {
        b.clone()
    } else if let Some((_, br)) = upstream.split_once('/') {
        br.to_string()
    } else if !current_branch.is_empty() {
        current_branch
    } else {
        return Err((2, "Cannot determine update branch; pass --branch.".to_string()));
    };

    if remote.is_empty() || remote.starts_with('-') {
        return Err((2, "Git remote name is invalid.".to_string()));
    }
    if !git_ok(&source, &["check-ref-format", "--branch", &branch]) {
        return Err((2, format!("Git branch '{branch}' is invalid.")));
    }
    if !git_ok(&source, &["remote", "get-url", "--", &remote]) {
        return Err((2, format!("Git remote '{remote}' is not configured.")));
    }

    let renderer = Renderer::new(opts.format, opts.color, paths);
    if !opts.quiet && opts.format == OutputFormat::Human {
        let _ = renderer.title(out, "update");
        let _ = renderer.meta(out, &format!("Checking {remote}/{branch}"));
    }

    let mut fetch_cmd = Command::new("git");
    fetch_cmd
        .arg("-C")
        .arg(&source)
        .args(["fetch", "--prune", &remote, &branch]);
    run_progress(&mut fetch_cmd, opts.quiet).map_err(|e| (1, e))?;

    let old = git_capture(&source, &["rev-parse", "HEAD"])
        .ok_or_else(|| (1, "Could not resolve current HEAD.".to_string()))?;
    let remote_ref = format!("{remote}/{branch}");
    let latest = git_capture(&source, &["rev-parse", &remote_ref])
        .ok_or_else(|| (1, format!("Could not resolve {remote_ref}.")))?;

    let mut count = 0u64;
    if old != latest {
        if !git_ok(&source, &["merge-base", "--is-ancestor", &old, &latest]) {
            return Err((
                2,
                "Remote branch cannot be fast-forwarded from the current source; refusing update."
                    .to_string(),
            ));
        }
        let range = format!("{old}..{latest}");
        count = git_capture(&source, &["rev-list", "--count", &range])
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(0);
    }

    let old_ver = git_capture(&source, &["rev-parse", &format!("{old}:versions.env")])
        .unwrap_or_else(|| "missing".to_string());
    let latest_ver = git_capture(&source, &["rev-parse", &format!("{latest}:versions.env")])
        .unwrap_or_else(|| "missing".to_string());
    let deps_changed = old_ver != latest_ver;

    let make_report = |status: &'static str, action: &'static str| UpdateReport {
        command: "update",
        action,
        status,
        remote: clean_text(&remote),
        branch: clean_text(&branch),
        current: old.clone(),
        latest: latest.clone(),
        commit_count: count,
        dependencies_changed: deps_changed,
    };

    if old == latest {
        let action = if opts.check_only { "check" } else { "update" };
        if !opts.quiet {
            render_update_result(&make_report("up-to-date", action), opts.format, &renderer, out)
                .map_err(|e| (1, e.to_string()))?;
        }
        return Ok(());
    }

    if opts.check_only {
        if !opts.quiet {
            render_update_result(&make_report("available", "check"), opts.format, &renderer, out)
                .map_err(|e| (1, e.to_string()))?;
        }
        return Ok(());
    }

    if !opts.force {
        if let Ok(diff_rep) = collect_diff(paths, false) {
            let modified: Vec<String> = diff_rep
                .entries
                .into_iter()
                .filter(|e| e.status == "modified")
                .map(|e| e.target)
                .collect();
            if !modified.is_empty() {
                return Err((
                    2,
                    format!(
                        "Managed files have local edits ({}). Inspect with `velm diff` or pass --force to overwrite.",
                        modified.join(", ")
                    ),
                ));
            }
        }
    }

    let apply_res = (|| -> Result<(), String> {
        let mut merge_cmd = Command::new("git");
        merge_cmd
            .arg("-C")
            .arg(&source)
            .args(["merge", "--ff-only", &latest]);
        run_progress(&mut merge_cmd, opts.quiet)?;
        apply_managed_revision(paths, &profile, no_terminal_config, opts.quiet)?;
        Ok(())
    })();

    if let Err(err) = apply_res {
        eprintln!("Could not update velm.");
        eprintln!("The previous source revision and managed configuration are being restored.");
        restore_managed_revision(paths, &old, &profile, no_terminal_config);
        return Err((1, err));
    }

    let _ = atomic_write(&state.join("previous-commit"), &format!("{old}\n"));
    let new_head = git_capture(&source, &["rev-parse", "HEAD"]).unwrap_or_else(|| latest.clone());
    if deps_changed {
        let _ = atomic_write(&state.join("deps-pending"), &format!("{new_head}\n"));
    } else {
        let _ = fs::remove_file(state.join("deps-pending"));
    }

    if !opts.quiet {
        render_update_result(&make_report("updated", "update"), opts.format, &renderer, out)
            .map_err(|e| (1, e.to_string()))?;
    }
    Ok(())
}

fn render_update_result(
    rep: &UpdateReport,
    format: OutputFormat,
    r: &Renderer,
    out: &mut impl Write,
) -> io::Result<()> {
    match format {
        OutputFormat::Json => {
            let s = serde_json::to_string(rep).map_err(io::Error::other)?;
            writeln!(out, "{s}")
        }
        OutputFormat::Plain => writeln!(
            out,
            "update\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            rep.status,
            rep.current,
            rep.latest,
            rep.commit_count,
            rep.remote,
            rep.branch,
            u8::from(rep.dependencies_changed)
        ),
        OutputFormat::Human => {
            let old_s = short_ref(&rep.current);
            let new_s = short_ref(&rep.latest);
            match rep.status {
                "up-to-date" => r.outcome(
                    out,
                    Tone::Success,
                    &format!("Up to date · {old_s} · {}/{}", rep.remote, rep.branch),
                ),
                "available" => {
                    r.outcome(
                        out,
                        Tone::Accent,
                        &format!(
                            "Update available · {} commit(s) · {old_s} → {new_s}",
                            rep.commit_count
                        ),
                    )?;
                    r.meta(out, &format!("{}/{}", rep.remote, rep.branch))?;
                    if rep.dependencies_changed {
                        r.section(out, "Attention")?;
                        r.attention(
                            out,
                            false,
                            "Dependencies",
                            "the available source changes dependency pins; sync after updating",
                        )?;
                    }
                    Ok(())
                }
                _ => {
                    r.section(out, "Updated")?;
                    r.row(out, "Source", &format!("{old_s} → {new_s}"), Tone::Text)?;
                    r.row(
                        out,
                        "Branch",
                        &format!("{}/{}", rep.remote, rep.branch),
                        Tone::Text,
                    )?;
                    if rep.dependencies_changed {
                        r.section(out, "Attention")?;
                        r.attention(
                            out,
                            false,
                            "Dependencies",
                            "dependency manifest changed; run velm deps sync",
                        )?;
                    }
                    r.outcome(out, Tone::Success, &format!("Updated · {new_s}"))
                }
            }
        }
    }
}

pub fn run_rollback(
    paths: &VelmPaths,
    opts: &RollbackOpts,
    out: &mut impl Write,
) -> Result<(), (u8, String)> {
    let source = paths.velm_source();
    let state = paths.velm_state();
    let prev_path = state.join("previous-commit");
    let prev = read_trimmed_file(&prev_path)
        .ok_or_else(|| (2, "No previous Git revision recorded.".to_string()))?;
    if !source.join(".git").exists() {
        return Err((2, "No previous Git revision recorded.".to_string()));
    }
    let valid_sha =
        (prev.len() == 40 || prev.len() == 64) && prev.bytes().all(|b| b.is_ascii_hexdigit());
    if !valid_sha {
        return Err((2, "Recorded rollback revision is invalid.".to_string()));
    }
    if !git_ok(&source, &["cat-file", "-e", &format!("{prev}^{{commit}}")]) {
        return Err((
            2,
            "Recorded rollback revision is not available in the installed source.".to_string(),
        ));
    }
    let dirty = git_capture(&source, &["status", "--porcelain"]).unwrap_or_default();
    if !dirty.is_empty() {
        return Err((
            2,
            "Installed source has local changes; refusing rollback.".to_string(),
        ));
    }
    let cur = git_capture(&source, &["rev-parse", "HEAD"])
        .ok_or_else(|| (1, "Could not resolve current HEAD.".to_string()))?;
    if cur == prev {
        return Err((
            2,
            "The recorded rollback revision is already active.".to_string(),
        ));
    }

    let default_profile = if cfg!(windows) { "workstation" } else { "server" };
    let profile = read_trimmed_file(&state.join("profile"))
        .unwrap_or_else(|| default_profile.to_string());
    let no_terminal_config =
        read_trimmed_file(&state.join("no-terminal-config")).as_deref() == Some("1");

    let cur_ver = git_capture(&source, &["rev-parse", &format!("{cur}:versions.env")])
        .unwrap_or_else(|| "missing".to_string());
    let target_ver = git_capture(&source, &["rev-parse", &format!("{prev}:versions.env")])
        .unwrap_or_else(|| "missing".to_string());
    let deps_changed = cur_ver != target_ver;

    let renderer = Renderer::new(opts.format, opts.color, paths);
    if !opts.quiet && opts.format == OutputFormat::Human {
        let _ = renderer.title(out, "rollback");
        let _ = renderer.section(out, "Plan");
        let _ = renderer.row(out, "Current", &short_ref(&cur), Tone::Text);
        let _ = renderer.row(out, "Target", &short_ref(&prev), Tone::Text);
        let _ = renderer.meta(
            out,
            "Managed configuration will be replaced. Local secrets and history are not touched.",
        );
    }

    let make_report = |status: &'static str| RollbackReport {
        command: "rollback",
        status,
        current: cur.clone(),
        target: prev.clone(),
        dependencies_changed: deps_changed,
    };

    if opts.dry_run {
        if !opts.quiet {
            render_rollback_result(&make_report("planned"), opts.format, &renderer, out)
                .map_err(|e| (1, e.to_string()))?;
        }
        return Ok(());
    }

    if !opts.yes {
        if opts.quiet {
            return Err((
                2,
                "Rollback requires --yes when --quiet is used.".to_string(),
            ));
        }
        if opts.format != OutputFormat::Human {
            return Err((
                2,
                "Rollback requires --yes for plain or JSON output.".to_string(),
            ));
        }
        if !io::stdin().is_terminal() {
            return Err((
                2,
                "Rollback requires --yes when stdin is not interactive.".to_string(),
            ));
        }
        eprint!("Continue? [y/N] ");
        let _ = io::stderr().flush();
        let mut reply = String::new();
        let _ = io::stdin().read_line(&mut reply);
        if !matches!(reply.trim().to_ascii_lowercase().as_str(), "y" | "yes") {
            render_rollback_result(&make_report("cancelled"), opts.format, &renderer, out)
                .map_err(|e| (1, e.to_string()))?;
            return Ok(());
        }
    }

    let apply_res = (|| -> Result<(), String> {
        let mut reset_cmd = Command::new("git");
        reset_cmd
            .arg("-C")
            .arg(&source)
            .args(["reset", "--hard", &prev]);
        run_progress(&mut reset_cmd, opts.quiet)?;
        apply_managed_revision(paths, &profile, no_terminal_config, opts.quiet)?;
        Ok(())
    })();

    if let Err(err) = apply_res {
        eprintln!("Could not complete rollback.");
        eprintln!(
            "The previously active source revision and managed configuration are being restored."
        );
        restore_managed_revision(paths, &cur, &profile, no_terminal_config);
        return Err((1, err));
    }

    let _ = atomic_write(&prev_path, &format!("{cur}\n"));
    if deps_changed {
        let _ = atomic_write(&state.join("deps-pending"), &format!("{prev}\n"));
    } else {
        let _ = fs::remove_file(state.join("deps-pending"));
    }

    if !opts.quiet {
        render_rollback_result(&make_report("rolled-back"), opts.format, &renderer, out)
            .map_err(|e| (1, e.to_string()))?;
    }
    Ok(())
}

fn render_rollback_result(
    rep: &RollbackReport,
    format: OutputFormat,
    r: &Renderer,
    out: &mut impl Write,
) -> io::Result<()> {
    match format {
        OutputFormat::Json => {
            let s = serde_json::to_string(rep).map_err(io::Error::other)?;
            writeln!(out, "{s}")
        }
        OutputFormat::Plain => writeln!(
            out,
            "rollback\t{}\t{}\t{}\t{}",
            rep.status,
            rep.current,
            rep.target,
            u8::from(rep.dependencies_changed)
        ),
        OutputFormat::Human => match rep.status {
            "planned" => r.outcome(out, Tone::Accent, "Dry run complete · no changes applied"),
            "cancelled" => r.outcome(out, Tone::Text, "Cancelled · no changes applied"),
            _ => {
                if rep.dependencies_changed {
                    r.section(out, "Attention")?;
                    r.attention(
                        out,
                        false,
                        "Dependencies",
                        "dependency manifest differs; run velm deps sync",
                    )?;
                }
                r.outcome(
                    out,
                    Tone::Success,
                    &format!("Rolled back · {}", short_ref(&rep.target)),
                )
            }
        },
    }
}
