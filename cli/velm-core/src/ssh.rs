use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;
use std::io::{self, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde::{Deserialize, Serialize};

use crate::paths::{canonicalize_clean, find_on_path, VelmPaths};
use crate::sha256::glob_match;
use crate::theme::{active_theme_name, is_valid_theme_name, load_manifest, resolve_theme_file};
use crate::backup::utc_stamp;
use crate::ui::{clean_text, ColorMode, OutputFormat, Palette, Renderer, Tone};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Default, Deserialize)]
pub struct HostsConfig {
    #[serde(default)]
    pub rule: Vec<HostRoleRule>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct HostRoleRule {
    pub pattern: String,
    pub env: String,
    #[serde(default)]
    pub tint: Option<String>,
    #[serde(default)]
    pub accent: Option<String>,
}

#[derive(Debug, Clone)]
struct SshBlock {
    patterns: Vec<String>,
    hostname: Option<String>,
    user: Option<String>,
    port: Option<String>,
    proxy_jump: Option<String>,
    identity_file: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SshHost {
    pub alias: String,
    pub hostname: Option<String>,
    pub user: Option<String>,
    pub port: Option<String>,
    pub proxy_jump: Option<String>,
    pub identity_file: Option<String>,
    pub env_role: Option<String>,
    pub tint: Option<String>,
    pub accent: Option<String>,
    pub source: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SshListReport {
    pub command: &'static str,
    pub action: &'static str,
    pub hosts: Vec<SshHost>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SshSyncReport {
    pub command: &'static str,
    pub action: &'static str,
    pub host: String,
    pub dry_run: bool,
    pub bootstrap: bool,
    pub theme: String,
    pub synced_files: Vec<String>,
    pub status: &'static str,
}

pub fn load_hosts_config(paths: &VelmPaths) -> HostsConfig {
    let p = paths.velm_config().join("hosts.toml");
    fs::read_to_string(p)
        .ok()
        .and_then(|s| toml::from_str::<HostsConfig>(&s).ok())
        .unwrap_or_default()
}

fn expand_include_pattern(ssh_dir: &Path, pattern: &str, home: &Path) -> Vec<PathBuf> {
    let expanded = if let Some(rest) = pattern.strip_prefix("~/").or_else(|| pattern.strip_prefix("~\\")) {
        home.join(rest)
    } else {
        let p = Path::new(pattern);
        if p.is_absolute() {
            p.to_path_buf()
        } else {
            ssh_dir.join(p)
        }
    };

    let s = expanded.to_string_lossy();
    if !s.contains('*') && !s.contains('?') {
        return if expanded.is_file() {
            vec![expanded]
        } else {
            Vec::new()
        };
    }

    let Some(parent) = expanded.parent() else {
        return Vec::new();
    };
    let Some(file_pat) = expanded.file_name().and_then(|n| n.to_str()) else {
        return Vec::new();
    };
    let Ok(rd) = fs::read_dir(parent) else {
        return Vec::new();
    };
    let mut matches: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| glob_match(file_pat, n, cfg!(windows)))
        })
        .collect();
    matches.sort();
    matches
}

fn parse_ssh_file(
    file: &Path,
    ssh_dir: &Path,
    home: &Path,
    visited: &mut BTreeSet<PathBuf>,
    blocks: &mut Vec<(SshBlock, String)>,
    depth: u8,
) {
    if depth >= 8 {
        return;
    }
    let canon = canonicalize_clean(file).unwrap_or_else(|_| file.to_path_buf());
    if !visited.insert(canon) {
        return;
    }
    let Ok(raw) = fs::read_to_string(file) else {
        return;
    };
    let src_str = file.to_string_lossy().into_owned();
    let mut current: Option<SshBlock> = None;

    for raw_line in raw.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (key, val) = match split_ssh_kv(line) {
            Some(pair) => pair,
            None => continue,
        };
        let key_lower = key.to_ascii_lowercase();
        match key_lower.as_str() {
            "include" => {
                if let Some(blk) = current.take() {
                    blocks.push((blk, src_str.clone()));
                }
                for pat in val.split_whitespace() {
                    let unquoted = pat.trim_matches('"');
                    for inc_file in expand_include_pattern(ssh_dir, unquoted, home) {
                        parse_ssh_file(&inc_file, ssh_dir, home, visited, blocks, depth + 1);
                    }
                }
            }
            "host" => {
                if let Some(blk) = current.take() {
                    blocks.push((blk, src_str.clone()));
                }
                let patterns: Vec<String> = val
                    .split_whitespace()
                    .map(|p| p.trim_matches('"').to_string())
                    .filter(|p| !p.is_empty())
                    .collect();
                current = Some(SshBlock {
                    patterns,
                    hostname: None,
                    user: None,
                    port: None,
                    proxy_jump: None,
                    identity_file: None,
                });
            }
            "match" => {
                if let Some(blk) = current.take() {
                    blocks.push((blk, src_str.clone()));
                }
            }
            "hostname" => {
                if let Some(blk) = current.as_mut() {
                    if blk.hostname.is_none() {
                        blk.hostname = Some(val.trim_matches('"').to_string());
                    }
                }
            }
            "user" => {
                if let Some(blk) = current.as_mut() {
                    if blk.user.is_none() {
                        blk.user = Some(val.trim_matches('"').to_string());
                    }
                }
            }
            "port" => {
                if let Some(blk) = current.as_mut() {
                    if blk.port.is_none() {
                        blk.port = Some(val.trim_matches('"').to_string());
                    }
                }
            }
            "proxyjump" => {
                if let Some(blk) = current.as_mut() {
                    if blk.proxy_jump.is_none() {
                        blk.proxy_jump = Some(val.trim_matches('"').to_string());
                    }
                }
            }
            "identityfile" => {
                if let Some(blk) = current.as_mut() {
                    if blk.identity_file.is_none() {
                        blk.identity_file = Some(val.trim_matches('"').to_string());
                    }
                }
            }
            _ => {}
        }
    }
    if let Some(blk) = current {
        blocks.push((blk, src_str));
    }
}

fn split_ssh_kv(line: &str) -> Option<(&str, &str)> {
    let mut split_at = None;
    for (i, ch) in line.char_indices() {
        if ch.is_whitespace() || ch == '=' {
            split_at = Some(i);
            break;
        }
    }
    let idx = split_at?;
    let key = line[..idx].trim();
    let rest = line[idx..].trim_start_matches(|c: char| c.is_whitespace() || c == '=');
    if key.is_empty() || rest.is_empty() {
        return None;
    }
    Some((key, rest.trim()))
}

fn pattern_list_matches(patterns: &[String], alias: &str) -> bool {
    let mut matched = false;
    for pat in patterns {
        if let Some(neg) = pat.strip_prefix('!') {
            if glob_match(neg, alias, true) {
                return false;
            }
        } else if glob_match(pat, alias, true) {
            matched = true;
        }
    }
    matched
}

fn classify_host(
    alias: &str,
    hostname: Option<&str>,
    cfg: &HostsConfig,
) -> (Option<String>, Option<String>, Option<String>) {
    for rule in &cfg.rule {
        if glob_match(&rule.pattern, alias, true)
            || hostname.is_some_and(|h| glob_match(&rule.pattern, h, true))
        {
            let env_lower = rule.env.to_ascii_lowercase();
            let (def_tint, def_acc) = default_role_colors(&env_lower);
            return (
                Some(clean_text(&env_lower)),
                rule.tint.clone().or(def_tint),
                rule.accent.clone().or(def_acc),
            );
        }
    }
    for candidate in std::iter::once(alias).chain(hostname) {
        let lower = candidate.to_ascii_lowercase();
        if lower.contains("prod") || lower.contains("prd") {
            let (tint, acc) = default_role_colors("prod");
            return (Some("prod".to_string()), tint, acc);
        }
        if lower.contains("stag") || lower.contains("stg") || lower.contains("preprod") {
            let (tint, acc) = default_role_colors("staging");
            return (Some("staging".to_string()), tint, acc);
        }
        if lower.contains("dev") || lower.contains("sandbox") || lower.contains("lab") {
            let (tint, acc) = default_role_colors("dev");
            return (Some("dev".to_string()), tint, acc);
        }
    }
    (None, None, None)
}

fn default_role_colors(role: &str) -> (Option<String>, Option<String>) {
    match role {
        "prod" => (Some("#221014".to_string()), Some("#E07880".to_string())),
        "staging" => (Some("#1F1810".to_string()), Some("#E8834A".to_string())),
        _ => (None, None),
    }
}

pub fn discover_hosts(paths: &VelmPaths) -> SshListReport {
    let ssh_dir = paths.home.join(".ssh");
    let config_file = ssh_dir.join("config");
    let hosts_cfg = load_hosts_config(paths);

    let mut visited = BTreeSet::new();
    let mut blocks: Vec<(SshBlock, String)> = Vec::new();
    if config_file.is_file() {
        parse_ssh_file(&config_file, &ssh_dir, &paths.home, &mut visited, &mut blocks, 0);
    }

    let mut concrete: BTreeMap<String, String> = BTreeMap::new();
    let mut order: Vec<String> = Vec::new();
    for (blk, src) in &blocks {
        for pat in &blk.patterns {
            if pat.starts_with('!') || pat.contains('*') || pat.contains('?') {
                continue;
            }
            if !concrete.contains_key(pat) {
                concrete.insert(pat.clone(), src.clone());
                order.push(pat.clone());
            }
        }
    }

    let mut hosts = Vec::new();
    for alias in order {
        let mut hostname = None;
        let mut user = None;
        let mut port = None;
        let mut proxy_jump = None;
        let mut identity_file = None;
        for (blk, _) in &blocks {
            if !pattern_list_matches(&blk.patterns, &alias) {
                continue;
            }
            if hostname.is_none() {
                hostname = blk.hostname.clone();
            }
            if user.is_none() {
                user = blk.user.clone();
            }
            if port.is_none() {
                port = blk.port.clone();
            }
            if proxy_jump.is_none() {
                proxy_jump = blk.proxy_jump.clone();
            }
            if identity_file.is_none() {
                identity_file = blk.identity_file.clone();
            }
        }
        let (env_role, tint, accent) =
            classify_host(&alias, hostname.as_deref(), &hosts_cfg);
        let source = concrete.remove(&alias).unwrap_or_default();
        hosts.push(SshHost {
            alias: clean_text(&alias),
            hostname: hostname.map(|s| clean_text(&s)),
            user: user.map(|s| clean_text(&s)),
            port: port.map(|s| clean_text(&s)),
            proxy_jump: proxy_jump.map(|s| clean_text(&s)),
            identity_file: identity_file.map(|s| clean_text(&s)),
            env_role,
            tint,
            accent,
            source,
        });
    }

    SshListReport {
        command: "ssh",
        action: "list",
        hosts,
    }
}

struct OscSessionGuard {
    restore_seq: Option<String>,
}

impl OscSessionGuard {
    fn enter(paths: &VelmPaths, host: &str, tint: Option<&str>, accent: Option<&str>) -> Self {
        let tty = io::stdout().is_terminal();
        let no_color = env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty());
        let dumb = env::var("TERM").ok().as_deref() == Some("dumb");
        let in_tmux = env::var_os("TMUX").is_some_and(|v| !v.is_empty());
        let live = env::var("VELM_LIVE_OSC").ok().as_deref() != Some("0");

        if !tty || dumb {
            return Self { restore_seq: None };
        }

        let safe_host = clean_text(host);
        let mut enter_seq = format!("\x1b]0;ssh · {safe_host}\x07");
        let mut restore_seq = String::new();

        if !no_color && !in_tmux && live {
            if let Some(bg_tint) = tint {
                enter_seq.push_str(&format!("\x1b]11;{bg_tint}\x07"));
                if let Some(cur_acc) = accent {
                    enter_seq.push_str(&format!("\x1b]12;{cur_acc}\x07"));
                }
                let active = active_theme_name(paths);
                if let Some((file, _)) = resolve_theme_file(paths, &active) {
                    if let Ok(m) = load_manifest(&file) {
                        restore_seq.push_str(&format!(
                            "\x1b]11;{}\x07\x1b]10;{}\x07\x1b]12;{}\x07",
                            m.bg, m.text, m.accent
                        ));
                    }
                }
                if restore_seq.is_empty() {
                    restore_seq.push_str("\x1b]111\x07\x1b]112\x07");
                }
            }
        }

        let mut out = io::stdout().lock();
        let _ = out.write_all(enter_seq.as_bytes());
        let _ = out.flush();

        Self {
            restore_seq: if restore_seq.is_empty() {
                None
            } else {
                Some(restore_seq)
            },
        }
    }
}

impl Drop for OscSessionGuard {
    fn drop(&mut self) {
        if let Some(seq) = &self.restore_seq {
            let mut out = io::stdout().lock();
            let _ = out.write_all(seq.as_bytes());
            let _ = out.flush();
        }
    }
}

pub fn connect_ssh(
    paths: &VelmPaths,
    host: &str,
    extra_args: &[String],
) -> Result<i32, String> {
    if host.is_empty() || host.starts_with('-') {
        return Err(format!("Invalid SSH host: {host}"));
    }
    let ssh_bin = find_on_path("ssh").ok_or_else(|| "ssh client not found on PATH.".to_string())?;
    let hosts_cfg = load_hosts_config(paths);
    let report = discover_hosts(paths);
    let matched = report.hosts.iter().find(|h| h.alias == host);

    let (role, tint, accent) = match matched {
        Some(h) => (h.env_role.clone(), h.tint.clone(), h.accent.clone()),
        None => classify_host(host, None, &hosts_cfg),
    };

    if let Some(env_name) = role.as_deref() {
        if env_name == "prod" || env_name == "staging" {
            let r = Renderer::with_tty(
                OutputFormat::Human,
                ColorMode::Auto,
                io::stderr().is_terminal(),
                Palette::load(paths),
            );
            let tone = if env_name == "prod" { Tone::Danger } else { Tone::Warning };
            let mut stderr = io::stderr().lock();
            let _ = writeln!(
                stderr,
                "{}",
                r.style(tone, &format!("{} ssh · {host} ({env_name})", r.glyphs.warn))
            );
        }
    }

    let _guard = OscSessionGuard::enter(paths, host, tint.as_deref(), accent.as_deref());
    let status = Command::new(ssh_bin)
        .arg("--")
        .arg(host)
        .args(extra_args)
        .status()
        .map_err(|e| format!("Failed to launch ssh: {e}"))?;
    Ok(status.code().unwrap_or(1))
}

/// Strictly non-secret allowlist for remote workbench preference sync.
pub fn collect_sync_payload(paths: &VelmPaths) -> Vec<(String, PathBuf)> {
    let mut items: Vec<(String, PathBuf)> = Vec::new();
    let cfg = paths.velm_config();

    for name in ["local.zsh", "local.tmux.conf", "appearance.toml"] {
        let p = cfg.join(name);
        if p.is_file() {
            items.push((format!(".config/velm/{name}"), p));
        }
    }

    let local_themes = paths.velm_local_themes();
    if let Ok(rd) = fs::read_dir(&local_themes) {
        let mut files: Vec<PathBuf> = rd
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_file() && p.extension().is_some_and(|e| e == "json"))
            .collect();
        files.sort();
        for f in files {
            if let Some(fname) = f.file_name().and_then(|n| n.to_str()) {
                items.push((format!(".config/velm/local-themes/{fname}"), f));
            }
        }
    }
    items
}

fn posix_single_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

pub fn sync_remote(
    paths: &VelmPaths,
    host: &str,
    bootstrap: bool,
    tag: Option<&str>,
    dry_run: bool,
    yes: bool,
    quiet: bool,
) -> Result<SshSyncReport, String> {
    if host.is_empty() || host.starts_with('-') {
        return Err(format!("Invalid SSH host: {host}"));
    }
    if let Some(t) = tag {
        let ok = !t.is_empty()
            && !t.contains("..")
            && t.bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'/' | b'-'));
        if !ok {
            return Err(format!("Invalid release tag: {t}"));
        }
    }

    let active_theme = active_theme_name(paths);
    let payload = collect_sync_payload(paths);
    let synced_files: Vec<String> = payload.iter().map(|(rel, _)| rel.clone()).collect();

    if dry_run {
        return Ok(SshSyncReport {
            command: "ssh",
            action: "sync",
            host: clean_text(host),
            dry_run: true,
            bootstrap,
            theme: active_theme,
            synced_files,
            status: "dry-run",
        });
    }

    let hosts_cfg = load_hosts_config(paths);
    let known = discover_hosts(paths);
    let matched = known.hosts.iter().find(|h| h.alias == host);
    let role = match matched {
        Some(h) => h.env_role.clone(),
        None => classify_host(host, None, &hosts_cfg).0,
    };
    if role.as_deref() == Some("prod") && !yes {
        if quiet || !io::stdin().is_terminal() {
            return Err(format!(
                "Refusing to sync to prod host '{host}' without --yes."
            ));
        }
        eprint!("Sync preferences to prod host '{host}'? [y/N] ");
        let _ = io::stderr().flush();
        let mut reply = String::new();
        let _ = io::stdin().read_line(&mut reply);
        if !matches!(reply.trim().to_ascii_lowercase().as_str(), "y" | "yes") {
            return Err("Cancelled.".to_string());
        }
    }

    let ssh_bin = find_on_path("ssh").ok_or_else(|| "ssh client not found on PATH.".to_string())?;
    let r = Renderer::with_tty(
        OutputFormat::Human,
        ColorMode::Auto,
        io::stderr().is_terminal(),
        Palette::load(paths),
    );

    if bootstrap {
        let url_ref = tag.unwrap_or("master");
        let tag_env = match tag {
            Some(t) => format!("VELM_TAG='{t}' "),
            None => String::new(),
        };
        let remote_cmd = format!(
            "if [ ! -x \"$HOME/.local/bin/velm\" ]; then curl -fsSL https://raw.githubusercontent.com/EithonX/velm/{url_ref}/bootstrap.sh | {tag_env}VELM_PROFILE=server bash -s -- --profile server --no-font; fi"
        );
        if !quiet {
            let mut stderr = io::stderr().lock();
            let _ = writeln!(
                stderr,
                "{}",
                r.style(Tone::Muted, &format!("{} bootstrap {host} (server)", r.glyphs.arrow))
            );
        }
        let status = Command::new(&ssh_bin)
            .args(["--", host, &remote_cmd])
            .status()
            .map_err(|e| format!("SSH bootstrap failed: {e}"))?;
        if !status.success() {
            return Err(format!("Remote bootstrap failed on {host} with {status}"));
        }
    }

    if !is_valid_theme_name(&active_theme) {
        return Err(format!(
            "Active theme name is invalid for remote sync: {active_theme}"
        ));
    }

    let stamp = utc_stamp(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0),
    );
    let bak_root = format!(".local/state/velm/backups/ssh-sync-{stamp}");

    for (rel, local_path) in &payload {
        if rel.contains("..") || rel.chars().any(char::is_control) {
            return Err(format!("Refusing to sync unsafe relative path: {rel}"));
        }
        let bytes = fs::read(local_path)
            .map_err(|e| format!("Could not read {}: {e}", local_path.display()))?;
        let parent = Path::new(rel)
            .parent()
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .unwrap_or_else(|| ".config/velm".to_string());
        let parent_q = posix_single_quote(&parent);
        let rel_q = posix_single_quote(rel);
        let bak_parent_q = posix_single_quote(&format!("{bak_root}/{parent}"));
        let bak_rel_q = posix_single_quote(&format!("{bak_root}/{rel}"));
        // Snapshot any pre-existing remote override before atomic replacement.
        let remote_cmd = format!(
            "mkdir -p \"$HOME\"/{parent_q} && if [ -f \"$HOME\"/{rel_q} ]; then mkdir -p \"$HOME\"/{bak_parent_q} && cp -p \"$HOME\"/{rel_q} \"$HOME\"/{bak_rel_q}; fi && tmp=\"$HOME\"/{rel_q}.velm-tmp.$$ && cat > \"$tmp\" && mv -f \"$tmp\" \"$HOME\"/{rel_q}"
        );
        if !quiet {
            let mut stderr = io::stderr().lock();
            let _ = writeln!(
                stderr,
                "{}",
                r.style(Tone::Muted, &format!("{} {rel} -> {host}:~/{rel}", r.glyphs.arrow))
            );
        }
        let mut child = Command::new(&ssh_bin)
            .args(["--", host, &remote_cmd])
            .stdin(Stdio::piped())
            .spawn()
            .map_err(|e| format!("Failed to start ssh upload: {e}"))?;
        if let Some(mut stdin) = child.stdin.take() {
            stdin
                .write_all(&bytes)
                .map_err(|e| format!("Failed writing {rel} to {host}: {e}"))?;
        }
        let status = child
            .wait()
            .map_err(|e| format!("SSH upload wait failed: {e}"))?;
        if !status.success() {
            return Err(format!("Failed syncing {rel} to {host}"));
        }
    }

    let theme_cmd = format!(
        "if [ -x \"$HOME/.local/bin/velm\" ]; then \"$HOME/.local/bin/velm\" theme '{active_theme}' --quiet; fi"
    );
    if !quiet {
        let mut stderr = io::stderr().lock();
        let _ = writeln!(
            stderr,
            "{}",
            r.style(Tone::Muted, &format!("{} theme '{active_theme}' on {host}", r.glyphs.arrow))
        );
    }
    let status = Command::new(&ssh_bin)
        .args(["--", host, &theme_cmd])
        .status()
        .map_err(|e| format!("Failed to apply remote theme: {e}"))?;
    if !status.success() {
        return Err(format!("Remote theme sync failed on {host}"));
    }

    Ok(SshSyncReport {
        command: "ssh",
        action: "sync",
        host: clean_text(host),
        dry_run: false,
        bootstrap,
        theme: active_theme,
        synced_files,
        status: "synced",
    })
}

pub fn render_ssh_list(
    report: &SshListReport,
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
            for h in &report.hosts {
                writeln!(
                    out,
                    "host\t{}\t{}\t{}\t{}\t{}",
                    h.alias,
                    h.user.as_deref().unwrap_or(""),
                    h.hostname.as_deref().unwrap_or(""),
                    h.port.as_deref().unwrap_or(""),
                    h.env_role.as_deref().unwrap_or("")
                )?;
            }
            Ok(())
        }
        OutputFormat::Human => {
            let r = Renderer::new(OutputFormat::Human, color, paths);
            r.title(out, "ssh")?;
            if report.hosts.is_empty() {
                r.outcome(out, Tone::Muted, "No SSH hosts found in ~/.ssh/config.")?;
                return r.hint(out, "velm ssh <user@host>");
            }
            r.section(out, "Hosts")?;
            for h in &report.hosts {
                let mut target = String::new();
                if let Some(u) = &h.user {
                    target.push_str(u);
                    target.push('@');
                }
                target.push_str(h.hostname.as_deref().unwrap_or(&h.alias));
                if let Some(p) = &h.port {
                    if p != "22" {
                        target.push(':');
                        target.push_str(p);
                    }
                }
                if let Some(jump) = &h.proxy_jump {
                    target.push_str(&format!("  via {jump}"));
                }
                let (tone, badge) = match h.env_role.as_deref() {
                    Some("prod") => (Tone::Danger, format!("{} prod · ", r.glyphs.warn)),
                    Some("staging") => (Tone::Warning, format!("{} staging · ", r.glyphs.warn)),
                    Some(other) => (Tone::Accent, format!("{other} · ")),
                    None => (Tone::Text, String::new()),
                };
                r.row(out, &h.alias, &format!("{badge}{target}"), tone)?;
            }
            writeln!(out)?;
            r.hint(out, "velm ssh <host> · velm ssh sync <host>")
        }
    }
}

pub fn render_ssh_sync(
    report: &SshSyncReport,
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
            "ssh_sync\t{}\t{}\t{}\t{}",
            report.status,
            report.host,
            report.theme,
            report.synced_files.len()
        ),
        OutputFormat::Human => {
            let r = Renderer::new(OutputFormat::Human, color, paths);
            r.title(out, "ssh sync")?;
            r.section(out, if report.dry_run { "Plan" } else { "Synced" })?;
            r.row(out, "Host", &report.host, Tone::Accent)?;
            r.row(out, "Theme", &report.theme, Tone::Text)?;
            r.row(
                out,
                "Bootstrap",
                if report.bootstrap { "enabled (server profile)" } else { "skipped" },
                Tone::Text,
            )?;
            let files_desc = if report.synced_files.is_empty() {
                "none (theme only)".to_string()
            } else {
                report.synced_files.join(", ")
            };
            r.row(out, "Preferences", &files_desc, Tone::Muted)?;
            r.meta(out, "SSH keys, tokens, and history databases are never synced.")?;
            if report.dry_run {
                r.outcome(out, Tone::Accent, "Dry run complete · no remote changes applied")
            } else {
                r.outcome(out, Tone::Success, &format!("Synced · {}", report.host))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn parses_ssh_config_with_include_wildcards_and_guardrails() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let base = std::env::temp_dir().join(format!("velm-ssh-{nanos}"));
        let home = base.join("home");
        let ssh = home.join(".ssh");
        let inc = ssh.join("config.d");
        fs::create_dir_all(&inc).unwrap();

        fs::write(
            ssh.join("config"),
            "Include config.d/*.conf\n\nHost prod-api\n  HostName 10.0.1.10\n  Port 2222\n\nHost *\n  User ubuntu\n",
        )
        .unwrap();
        fs::write(
            inc.join("staging.conf"),
            "Host staging-web\n  HostName 10.0.2.20\n  ProxyJump bastion\n",
        )
        .unwrap();

        let paths = VelmPaths {
            config_root: home.join(".config"),
            cache_root: home.join(".cache"),
            data_root: home.join(".local/share"),
            state_root: home.join(".local/state"),
            home,
        };

        let report = discover_hosts(&paths);
        assert_eq!(report.hosts.len(), 2);
        let staging = report.hosts.iter().find(|h| h.alias == "staging-web").unwrap();
        assert_eq!(staging.user.as_deref(), Some("ubuntu"));
        assert_eq!(staging.proxy_jump.as_deref(), Some("bastion"));
        assert_eq!(staging.env_role.as_deref(), Some("staging"));

        let prod = report.hosts.iter().find(|h| h.alias == "prod-api").unwrap();
        assert_eq!(prod.hostname.as_deref(), Some("10.0.1.10"));
        assert_eq!(prod.port.as_deref(), Some("2222"));
        assert_eq!(prod.user.as_deref(), Some("ubuntu"));
        assert_eq!(prod.env_role.as_deref(), Some("prod"));
        assert!(prod.tint.is_some());

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn sync_payload_excludes_secrets_and_windows_profile() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let home = std::env::temp_dir().join(format!("velm-sync-{nanos}"));
        let cfg = home.join(".config/velm");
        fs::create_dir_all(cfg.join("local-themes")).unwrap();
        fs::write(cfg.join("local.zsh"), "alias k=kubectl\n").unwrap();
        fs::write(cfg.join("local.ps1"), "# windows only\n").unwrap();
        fs::write(cfg.join("secrets.env"), "TOKEN=123\n").unwrap();
        fs::write(cfg.join("local-themes/custom.json"), "{}\n").unwrap();

        let paths = VelmPaths {
            config_root: home.join(".config"),
            cache_root: home.join(".cache"),
            data_root: home.join(".local/share"),
            state_root: home.join(".local/state"),
            home,
        };

        let items = collect_sync_payload(&paths);
        let rels: Vec<&str> = items.iter().map(|(r, _)| r.as_str()).collect();
        assert!(rels.contains(&".config/velm/local.zsh"));
        assert!(rels.contains(&".config/velm/local-themes/custom.json"));
        assert!(!rels.contains(&".config/velm/local.ps1"));
        assert!(!rels.contains(&".config/velm/secrets.env"));

        let _ = fs::remove_dir_all(&paths.home);
    }
}
