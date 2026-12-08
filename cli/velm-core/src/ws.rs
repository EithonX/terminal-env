use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;
use std::io::{self, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;

use serde::{Deserialize, Serialize};

use crate::context::resolve_context;
use crate::directive;
use crate::git_info::discover_repo;
use crate::paths::{canonicalize_clean, find_on_path, VelmPaths};
use crate::sha256::sha256_hex;
use crate::theme::atomic_write;
use crate::ui::{clean_text, display_safe, ColorMode, OutputFormat, Renderer, Tone};

const SKIP_DIRS: &[&str] = &[
    ".git",
    "node_modules",
    "target",
    "dist",
    "build",
    "vendor",
    ".venv",
    "venv",
    "__pycache__",
    ".cache",
    ".tox",
    ".next",
    ".nuxt",
];

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct WorkspacesConfig {
    #[serde(default)]
    pub roots: Vec<String>,
    #[serde(default)]
    pub max_depth: Option<usize>,
    #[serde(default)]
    pub pin: Vec<PinnedWorkspace>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct PinnedWorkspace {
    pub name: String,
    pub path: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct WorkspaceManifest {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub layout: Vec<WorkspacePane>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct WorkspacePane {
    #[allow(dead_code)]
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub command: Option<String>,
    #[serde(default)]
    pub split: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
struct TrustStore {
    #[serde(default)]
    entries: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct WorkspaceEntry {
    pub name: String,
    pub path: String,
    pub pinned: bool,
    pub branch: Option<String>,
    pub context: String,
    pub context_state: String,
    pub has_manifest: bool,
    pub trusted: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct WorkspaceListReport {
    pub command: &'static str,
    pub action: &'static str,
    pub workspaces: Vec<WorkspaceEntry>,
}

#[derive(Debug, Clone, Serialize)]
pub struct WorkspaceOpenReport {
    pub command: &'static str,
    pub action: &'static str,
    pub name: String,
    pub path: String,
    pub mode: &'static str,
    pub layout_applied: bool,
    pub untrusted_manifest: bool,
}

pub fn expand_tilde(raw: &str, home: &Path) -> PathBuf {
    if raw == "~" {
        return home.to_path_buf();
    }
    if let Some(rest) = raw.strip_prefix("~/").or_else(|| raw.strip_prefix("~\\")) {
        return home.join(rest);
    }
    PathBuf::from(raw)
}

pub fn config_path(paths: &VelmPaths) -> PathBuf {
    paths.velm_config().join("workspaces.toml")
}

pub fn trust_store_path(paths: &VelmPaths) -> PathBuf {
    paths.velm_state().join("trusted-workspaces.json")
}

pub fn load_config(paths: &VelmPaths) -> WorkspacesConfig {
    let p = config_path(paths);
    fs::read_to_string(p)
        .ok()
        .and_then(|s| toml::from_str::<WorkspacesConfig>(&s).ok())
        .unwrap_or_default()
}

pub fn save_config(paths: &VelmPaths, cfg: &WorkspacesConfig) -> Result<(), String> {
    let body = toml::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    atomic_write(&config_path(paths), &body).map_err(|e| e.to_string())
}

fn load_trust_store(paths: &VelmPaths) -> TrustStore {
    let p = trust_store_path(paths);
    fs::read_to_string(p)
        .ok()
        .and_then(|s| serde_json::from_str::<TrustStore>(&s).ok())
        .unwrap_or_default()
}

fn save_trust_store(paths: &VelmPaths, store: &TrustStore) -> Result<(), String> {
    let body = format!(
        "{}\n",
        serde_json::to_string_pretty(store).map_err(|e| e.to_string())?
    );
    atomic_write(&trust_store_path(paths), &body).map_err(|e| e.to_string())
}

fn manifest_hash(dir: &Path) -> Option<String> {
    let bytes = fs::read(dir.join(".velm.toml")).ok()?;
    Some(sha256_hex(&bytes))
}

pub fn is_manifest_trusted(paths: &VelmPaths, dir: &Path) -> bool {
    let Some(hash) = manifest_hash(dir) else {
        return false;
    };
    let store = load_trust_store(paths);
    let key = canonicalize_clean(dir)
        .unwrap_or_else(|_| dir.to_path_buf())
        .to_string_lossy()
        .into_owned();
    store.entries.get(&key).is_some_and(|h| h == &hash)
}

pub fn trust_workspace(
    paths: &VelmPaths,
    dir: &Path,
    yes: bool,
    quiet: bool,
) -> Result<(String, String, Vec<String>), String> {
    let canon = canonicalize_clean(dir)
        .map_err(|_| format!("Workspace directory does not exist: {}", dir.display()))?;
    let manifest = canon.join(".velm.toml");
    let bytes = fs::read(&manifest)
        .map_err(|_| format!("No .velm.toml found in {}", canon.display()))?;
    let raw = String::from_utf8(bytes.clone())
        .map_err(|_| format!("{} is not valid UTF-8", manifest.display()))?;
    let parsed: WorkspaceManifest = toml::from_str(&raw)
        .map_err(|e| format!("Invalid .velm.toml in {}: {e}", canon.display()))?;

    let commands: Vec<String> = parsed
        .layout
        .iter()
        .filter_map(|p| p.command.as_deref().map(str::trim))
        .filter(|c| !c.is_empty())
        .map(clean_text)
        .collect();

    if !commands.is_empty() && !yes {
        if quiet || !io::stdin().is_terminal() {
            return Err(format!(
                ".velm.toml defines {} layout command(s); review it and rerun with --yes.",
                commands.len()
            ));
        }
        eprintln!("Layout commands in {}:", manifest.display());
        for cmd in &commands {
            eprintln!("  {cmd}");
        }
        eprint!("Trust these commands? [y/N] ");
        let _ = io::stderr().flush();
        let mut reply = String::new();
        let _ = io::stdin().read_line(&mut reply);
        if !matches!(reply.trim().to_ascii_lowercase().as_str(), "y" | "yes") {
            return Err("Cancelled.".to_string());
        }
    }

    let hash = sha256_hex(&bytes);
    let key = canon.to_string_lossy().into_owned();
    let mut store = load_trust_store(paths);
    store.entries.insert(key.clone(), hash.clone());
    save_trust_store(paths, &store)?;
    Ok((key, hash, commands))
}

pub fn untrust_workspace(paths: &VelmPaths, dir: &Path) -> Result<bool, String> {
    let canon = canonicalize_clean(dir).unwrap_or_else(|_| dir.to_path_buf());
    let key = canon.to_string_lossy().into_owned();
    let mut store = load_trust_store(paths);
    let removed = store.entries.remove(&key).is_some();
    save_trust_store(paths, &store)?;
    Ok(removed)
}

pub fn pin_workspace(
    paths: &VelmPaths,
    dir: &Path,
    alias: Option<&str>,
) -> Result<PinnedWorkspace, String> {
    let canon = canonicalize_clean(dir)
        .map_err(|_| format!("Not a directory: {}", dir.display()))?;
    if !canon.is_dir() {
        return Err(format!("Not a directory: {}", canon.display()));
    }
    let name = match alias {
        Some(a) if !a.trim().is_empty() => clean_text(a.trim()),
        _ => canon
            .file_name()
            .map(|s| clean_text(&s.to_string_lossy()))
            .unwrap_or_else(|| "workspace".to_string()),
    };
    let path_str = canon.to_string_lossy().into_owned();
    let mut cfg = load_config(paths);
    cfg.pin.retain(|p| p.name != name);
    let entry = PinnedWorkspace {
        name: name.clone(),
        path: path_str,
    };
    cfg.pin.push(entry.clone());
    save_config(paths, &cfg)?;
    Ok(entry)
}

pub fn unpin_workspace(paths: &VelmPaths, name: &str) -> Result<bool, String> {
    let mut cfg = load_config(paths);
    let before = cfg.pin.len();
    cfg.pin.retain(|p| p.name != name);
    let removed = cfg.pin.len() != before;
    if removed {
        save_config(paths, &cfg)?;
    }
    Ok(removed)
}

fn scan_root(dir: &Path, depth: usize, max_depth: usize, out: &mut Vec<PathBuf>) {
    if depth > max_depth {
        return;
    }
    if dir.join(".git").exists() {
        out.push(dir.to_path_buf());
        return;
    }
    if depth == max_depth {
        return;
    }
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if !ft.is_dir() {
            continue;
        }
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if name_str.starts_with('.') || SKIP_DIRS.contains(&name_str.as_ref()) {
            continue;
        }
        scan_root(&entry.path(), depth + 1, max_depth, out);
    }
}

pub fn discover_workspaces(paths: &VelmPaths) -> WorkspaceListReport {
    discover_workspaces_with_context(paths, true)
}

pub fn discover_workspaces_fast(paths: &VelmPaths) -> WorkspaceListReport {
    discover_workspaces_with_context(paths, false)
}

fn discover_workspaces_with_context(paths: &VelmPaths, probe_context: bool) -> WorkspaceListReport {
    let cfg = load_config(paths);
    let trust_store = load_trust_store(paths);
    let max_depth = cfg.max_depth.unwrap_or(2).clamp(1, 5);

    let roots: Vec<PathBuf> = if !cfg.roots.is_empty() {
        cfg.roots
            .iter()
            .map(|r| expand_tilde(r, &paths.home))
            .filter(|p| p.is_dir())
            .collect()
    } else {
        ["work", "projects", "code", "src", "dev", "repos"]
            .iter()
            .map(|r| paths.home.join(r))
            .filter(|p| p.is_dir())
            .collect()
    };

    let mut candidates: Vec<(String, PathBuf, bool)> = Vec::new();
    let mut seen_paths: BTreeSet<String> = BTreeSet::new();

    for pin in &cfg.pin {
        let p = expand_tilde(&pin.path, &paths.home);
        if p.is_dir() {
            let canon = canonicalize_clean(&p).unwrap_or(p);
            let key = canon.to_string_lossy().into_owned();
            if seen_paths.insert(key) {
                candidates.push((pin.name.clone(), canon, true));
            }
        }
    }

    let mut scanned = Vec::new();
    for root in roots {
        scan_root(&root, 0, max_depth, &mut scanned);
    }
    scanned.sort();
    for p in scanned {
        let canon = canonicalize_clean(&p).unwrap_or(p);
        let key = canon.to_string_lossy().into_owned();
        if seen_paths.insert(key) {
            let name = canon
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "repo".to_string());
            candidates.push((name, canon, false));
        }
    }

    let inspect = |name: String, dir: PathBuf, pinned: bool| -> WorkspaceEntry {
        let branch = discover_repo(&dir, true).and_then(|r| r.branch.or(r.commit));
        let (ctx_text, ctx_state) = if probe_context {
            match resolve_context(&dir, true) {
                Ok(c) => (c.prompt.text, c.prompt.state),
                Err(_) => (String::new(), "normal".to_string()),
            }
        } else {
            (String::new(), "normal".to_string())
        };
        let path_str = dir.to_string_lossy().into_owned();
        let m_hash = manifest_hash(&dir);
        let has_manifest = m_hash.is_some();
        let trusted = m_hash
            .as_deref()
            .is_some_and(|h| trust_store.entries.get(&path_str).is_some_and(|t| t == h));
        WorkspaceEntry {
            name: clean_text(&name),
            path: path_str,
            pinned,
            branch: branch.map(|b| clean_text(&b)),
            context: clean_text(&ctx_text),
            context_state: ctx_state,
            has_manifest,
            trusted,
        }
    };

    let mut entries: Vec<WorkspaceEntry> = if !probe_context || candidates.len() <= 2 {
        candidates
            .into_iter()
            .map(|(n, d, p)| inspect(n, d, p))
            .collect()
    } else {
        let mut out = Vec::with_capacity(candidates.len());
        let inspect_ref = &inspect;
        for chunk in candidates.chunks(8) {
            let chunk_res: Vec<WorkspaceEntry> = thread::scope(|scope| {
                let handles: Vec<_> = chunk
                    .iter()
                    .map(|(n, d, p)| {
                        let (n, d, p) = (n.clone(), d.clone(), *p);
                        scope.spawn(move || inspect_ref(n, d, p))
                    })
                    .collect();
                handles.into_iter().filter_map(|h| h.join().ok()).collect()
            });
            out.extend(chunk_res);
        }
        out
    };

    entries.sort_by(|a, b| {
        b.pinned
            .cmp(&a.pinned)
            .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
            .then_with(|| a.path.cmp(&b.path))
    });

    WorkspaceListReport {
        command: "ws",
        action: "list",
        workspaces: entries,
    }
}

pub fn resolve_workspace_target(
    paths: &VelmPaths,
    selector: &str,
) -> Result<WorkspaceEntry, String> {
    let direct = expand_tilde(selector, &paths.home);
    if direct.is_dir() {
        let canon = canonicalize_clean(&direct).unwrap_or(direct);
        let name = canon
            .file_name()
            .map(|s| clean_text(&s.to_string_lossy()))
            .unwrap_or_else(|| "workspace".to_string());
        let has_manifest = canon.join(".velm.toml").is_file();
        let trusted = is_manifest_trusted(paths, &canon);
        return Ok(WorkspaceEntry {
            name,
            path: canon.to_string_lossy().into_owned(),
            pinned: false,
            branch: discover_repo(&canon, true).and_then(|r| r.branch.or(r.commit)),
            context: String::new(),
            context_state: "normal".to_string(),
            has_manifest,
            trusted,
        });
    }

    let report = discover_workspaces(paths);
    let exact: Vec<&WorkspaceEntry> = report
        .workspaces
        .iter()
        .filter(|w| w.name.eq_ignore_ascii_case(selector))
        .collect();
    if exact.len() == 1 {
        return Ok(exact[0].clone());
    }
    if exact.len() > 1 {
        let paths_list: Vec<&str> = exact.iter().map(|w| w.path.as_str()).collect();
        return Err(format!(
            "Multiple workspaces named '{selector}': {}. Pass an explicit path or pin a unique alias.",
            paths_list.join(", ")
        ));
    }

    let needle = selector.to_ascii_lowercase();
    let partial: Vec<&WorkspaceEntry> = report
        .workspaces
        .iter()
        .filter(|w| w.name.to_ascii_lowercase().contains(&needle))
        .collect();
    match partial.as_slice() {
        [one] => Ok((*one).clone()),
        [] => Err(format!(
            "Workspace not found: {selector}\nRun `velm ws list` to see discovered workspaces or `velm ws pin <path>`."
        )),
        many => {
            let names: Vec<&str> = many.iter().map(|w| w.name.as_str()).collect();
            Err(format!(
                "Ambiguous workspace '{selector}'; matches: {}",
                names.join(", ")
            ))
        }
    }
}

#[cfg(not(windows))]
fn tmux_session_slug(name: &str) -> String {
    let slug: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    if slug.is_empty() {
        "velm".to_string()
    } else {
        slug
    }
}

pub fn open_workspace(
    paths: &VelmPaths,
    selector: &str,
    prefer_tmux: bool,
) -> Result<WorkspaceOpenReport, String> {
    let entry = resolve_workspace_target(paths, selector)?;
    let dir = PathBuf::from(&entry.path);
    let manifest = if entry.has_manifest && entry.trusted {
        fs::read_to_string(dir.join(".velm.toml"))
            .ok()
            .and_then(|s| toml::from_str::<WorkspaceManifest>(&s).ok())
    } else {
        None
    };
    let untrusted_manifest = entry.has_manifest && !entry.trusted;
    let session_name = manifest
        .as_ref()
        .and_then(|m| m.name.as_deref())
        .unwrap_or(&entry.name);

    #[cfg(not(windows))]
    {
        let in_tmux = env::var_os("TMUX").is_some_and(|v| !v.is_empty());
        if (in_tmux || prefer_tmux) && find_on_path("tmux").is_some() {
            let slug = tmux_session_slug(session_name);
            let exists = Command::new("tmux")
                .args(["has-session", "-t", &slug])
                .output()
                .is_ok_and(|o| o.status.success());
            let mut layout_applied = false;
            if !exists {
                let created = Command::new("tmux")
                    .args(["new-session", "-ds", &slug, "-c"])
                    .arg(&dir)
                    .status()
                    .map_err(|e| format!("Failed to create tmux session: {e}"))?;
                if !created.success() {
                    return Err(format!("tmux new-session failed for {slug}"));
                }
                if let Some(m) = &manifest {
                    for (idx, pane) in m.layout.iter().enumerate() {
                        if idx > 0 {
                            let split_flag = if pane.split.as_deref() == Some("vertical") {
                                "-v"
                            } else {
                                "-h"
                            };
                            let _ = Command::new("tmux")
                                .args(["split-window", split_flag, "-t", &slug, "-c"])
                                .arg(&dir)
                                .status();
                        }
                        if let Some(cmd) = &pane.command {
                            if !cmd.trim().is_empty() {
                                let _ = Command::new("tmux")
                                    .args(["send-keys", "-t", &slug, "--", cmd, "C-m"])
                                    .status();
                            }
                        }
                        layout_applied = true;
                    }
                }
            }
            let switch_status = if in_tmux {
                Command::new("tmux")
                    .args(["switch-client", "-t", &slug])
                    .status()
            } else {
                Command::new("tmux")
                    .args(["attach-session", "-t", &slug])
                    .status()
            }
            .map_err(|e| format!("Failed to switch tmux session: {e}"))?;
            if !switch_status.success() {
                return Err(format!("Could not attach/switch to tmux session '{slug}'"));
            }
            return Ok(WorkspaceOpenReport {
                command: "ws",
                action: "open",
                name: entry.name,
                path: entry.path,
                mode: "tmux",
                layout_applied,
                untrusted_manifest,
            });
        }
    }
    #[cfg(windows)]
    let _ = prefer_tmux;

    #[cfg(windows)]
    if let Some(m) = &manifest {
        if !m.layout.is_empty()
            && env::var_os("WT_SESSION").is_some()
            && find_on_path("wt.exe").is_some()
        {
            let mut wt_args: Vec<String> = vec![
                "-w".into(),
                "0".into(),
                "new-tab".into(),
                "-d".into(),
                entry.path.clone(),
                "--title".into(),
                session_name.to_string(),
            ];
            if let Some(cmd) = m.layout[0].command.as_deref().filter(|c| !c.trim().is_empty()) {
                wt_args.extend(["pwsh.exe".into(), "-NoExit".into(), "-Command".into(), cmd.replace(';', r"\;")]);
            }
            for pane in &m.layout[1..] {
                wt_args.push(";".into());
                wt_args.push("split-pane".into());
                wt_args.push(if pane.split.as_deref() == Some("vertical") {
                    "-H".into()
                } else {
                    "-V".into()
                });
                wt_args.extend(["-d".into(), entry.path.clone()]);
                if let Some(cmd) = pane.command.as_deref().filter(|c| !c.trim().is_empty()) {
                    wt_args.extend(["pwsh.exe".into(), "-NoExit".into(), "-Command".into(), cmd.replace(';', r"\;")]);
                }
            }
            let status = Command::new("wt.exe")
                .args(&wt_args)
                .status()
                .map_err(|e| format!("Failed to launch wt.exe layout: {e}"))?;
            if status.success() {
                return Ok(WorkspaceOpenReport {
                    command: "ws",
                    action: "open",
                    name: entry.name,
                    path: entry.path,
                    mode: "windows-terminal",
                    layout_applied: true,
                    untrusted_manifest,
                });
            }
        }
    }
    #[cfg(not(windows))]
    let _ = session_name;

    let emitted = directive::emit_cd(&dir).map_err(|e| e.to_string())?;
    if emitted {
        let _ = directive::emit_title(&entry.name);
    }

    Ok(WorkspaceOpenReport {
        command: "ws",
        action: "open",
        name: entry.name,
        path: entry.path,
        mode: if emitted { "directive" } else { "path" },
        layout_applied: false,
        untrusted_manifest,
    })
}

pub fn render_workspace_list(
    report: &WorkspaceListReport,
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
            for w in &report.workspaces {
                writeln!(
                    out,
                    "workspace\t{}\t{}\t{}\t{}\t{}\t{}",
                    w.name,
                    display_safe(&w.path),
                    w.branch.as_deref().unwrap_or(""),
                    w.context,
                    u8::from(w.pinned),
                    u8::from(w.trusted)
                )?;
            }
            Ok(())
        }
        OutputFormat::Human => {
            let r = Renderer::new(OutputFormat::Human, color, paths);
            r.title(out, "workspaces")?;
            if report.workspaces.is_empty() {
                r.outcome(out, Tone::Muted, "No Git workspaces discovered.")?;
                return r.hint(out, "velm ws pin .");
            }
            r.section(out, "Workspaces")?;
            for w in &report.workspaces {
                let mut parts: Vec<String> = Vec::new();
                if let Some(br) = &w.branch {
                    parts.push(br.clone());
                }
                if !w.context.is_empty() {
                    parts.push(w.context.clone());
                }
                if w.pinned {
                    parts.push("pinned".to_string());
                }
                if w.has_manifest {
                    parts.push(if w.trusted {
                        "layout:trusted".to_string()
                    } else {
                        "layout:untrusted".to_string()
                    });
                }
                let detail = if parts.is_empty() {
                    display_safe(&w.path)
                } else {
                    format!("{}  · {}", parts.join(" · "), display_safe(&w.path))
                };
                let tone = if w.context_state == "warning" {
                    Tone::Warning
                } else if w.pinned {
                    Tone::Accent
                } else {
                    Tone::Text
                };
                r.row(out, &w.name, &detail, tone)?;
            }
            writeln!(out)?;
            r.hint(out, "velm ws <name> · velm ws trust")
        }
    }
}

pub fn render_workspace_open(
    report: &WorkspaceOpenReport,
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
            "workspace\topen\t{}\t{}\t{}",
            report.name,
            display_safe(&report.path),
            report.mode
        ),
        OutputFormat::Human => {
            let r = Renderer::new(OutputFormat::Human, color, paths);
            if report.untrusted_manifest {
                r.attention(
                    out,
                    false,
                    &report.name,
                    ".velm.toml layout skipped (untrusted); run `velm ws trust` to enable",
                )?;
            }
            if report.mode == "path" {
                writeln!(out, "{}", display_safe(&report.path))
            } else {
                r.outcome(
                    out,
                    Tone::Success,
                    &format!("{} {} ({})", r.glyphs.arrow, report.name, report.mode),
                )
            }
        }
    }
}

pub fn render_workspace_pin(
    pinned: &PinnedWorkspace,
    format: OutputFormat,
    color: ColorMode,
    paths: &VelmPaths,
    out: &mut impl Write,
) -> io::Result<()> {
    match format {
        OutputFormat::Json => {
            let payload = serde_json::json!({
                "command": "ws",
                "action": "pin",
                "name": pinned.name,
                "path": pinned.path,
            });
            writeln!(
                out,
                "{}",
                serde_json::to_string(&payload).map_err(io::Error::other)?
            )
        }
        OutputFormat::Plain => writeln!(
            out,
            "workspace\tpinned\t{}\t{}",
            pinned.name,
            display_safe(&pinned.path)
        ),
        OutputFormat::Human => {
            let r = Renderer::new(OutputFormat::Human, color, paths);
            r.title(out, "workspaces")?;
            r.row(out, &pinned.name, &display_safe(&pinned.path), Tone::Accent)?;
            r.outcome(out, Tone::Success, "Workspace pinned")
        }
    }
}

pub fn render_workspace_unpin(
    name: &str,
    format: OutputFormat,
    color: ColorMode,
    paths: &VelmPaths,
    out: &mut impl Write,
) -> io::Result<()> {
    match format {
        OutputFormat::Json => {
            let payload = serde_json::json!({
                "command": "ws",
                "action": "unpin",
                "name": name,
            });
            writeln!(
                out,
                "{}",
                serde_json::to_string(&payload).map_err(io::Error::other)?
            )
        }
        OutputFormat::Plain => writeln!(out, "workspace\tunpinned\t{}", clean_text(name)),
        OutputFormat::Human => {
            let r = Renderer::new(OutputFormat::Human, color, paths);
            r.outcome(out, Tone::Success, &format!("Unpinned · {}", clean_text(name)))
        }
    }
}

pub fn render_workspace_trust(
    dir_str: &str,
    hash: &str,
    format: OutputFormat,
    color: ColorMode,
    paths: &VelmPaths,
    out: &mut impl Write,
) -> io::Result<()> {
    match format {
        OutputFormat::Json => {
            let payload = serde_json::json!({
                "command": "ws",
                "action": "trust",
                "path": dir_str,
                "sha256": hash,
            });
            writeln!(
                out,
                "{}",
                serde_json::to_string(&payload).map_err(io::Error::other)?
            )
        }
        OutputFormat::Plain => writeln!(out, "workspace\ttrusted\t{}\t{hash}", display_safe(dir_str)),
        OutputFormat::Human => {
            let r = Renderer::new(OutputFormat::Human, color, paths);
            let short: String = hash.chars().take(12).collect();
            r.title(out, "workspaces")?;
            r.row(out, "Trusted", &display_safe(dir_str), Tone::Accent)?;
            r.row(out, "Manifest", &format!("sha256:{short}"), Tone::Muted)?;
            r.outcome(out, Tone::Success, "Workspace layout trusted")
        }
    }
}

pub fn render_workspace_untrust(
    removed: bool,
    format: OutputFormat,
    color: ColorMode,
    paths: &VelmPaths,
    out: &mut impl Write,
) -> io::Result<()> {
    match format {
        OutputFormat::Json => {
            let payload = serde_json::json!({
                "command": "ws",
                "action": "untrust",
                "removed": removed,
            });
            writeln!(
                out,
                "{}",
                serde_json::to_string(&payload).map_err(io::Error::other)?
            )
        }
        OutputFormat::Plain => writeln!(out, "workspace\tuntrusted\t{}", u8::from(removed)),
        OutputFormat::Human => {
            let r = Renderer::new(OutputFormat::Human, color, paths);
            let msg = if removed {
                "Workspace trust revoked"
            } else {
                "Workspace was not trusted"
            };
            r.outcome(out, Tone::Text, msg)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn trust_store_invalidates_when_velm_toml_changes() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let base = std::env::temp_dir().join(format!("velm-ws-trust-{nanos}"));
        let home = base.join("home");
        let proj = base.join("api");
        fs::create_dir_all(&home).unwrap();
        fs::create_dir_all(&proj).unwrap();
        let paths = VelmPaths {
            config_root: home.join(".config"),
            cache_root: home.join(".cache"),
            data_root: home.join(".local/share"),
            state_root: home.join(".local/state"),
            home,
        };

        fs::write(proj.join(".velm.toml"), "name = \"api\"\n").unwrap();
        assert!(!is_manifest_trusted(&paths, &proj));
        let (_, hash1, _) = trust_workspace(&paths, &proj, true, true).unwrap();
        assert_eq!(hash1.len(), 64);
        assert!(is_manifest_trusted(&paths, &proj));

        // Tampering with .velm.toml must immediately revoke trust (fail-closed)!
        fs::write(
            proj.join(".velm.toml"),
            "name = \"api\"\n[[layout]]\ncommand = \"echo pwn\"\n",
        )
        .unwrap();
        assert!(!is_manifest_trusted(&paths, &proj));

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn pin_and_discover_workspace_roundtrip() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let base = std::env::temp_dir().join(format!("velm-ws-pin-{nanos}"));
        let home = base.join("home");
        let repo_dir = base.join("work-repo");
        fs::create_dir_all(&home).unwrap();
        fs::create_dir_all(repo_dir.join(".git")).unwrap();
        fs::write(repo_dir.join(".git/HEAD"), "ref: refs/heads/dev\n").unwrap();
        let paths = VelmPaths {
            config_root: home.join(".config"),
            cache_root: home.join(".cache"),
            data_root: home.join(".local/share"),
            state_root: home.join(".local/state"),
            home,
        };

        let pinned = pin_workspace(&paths, &repo_dir, Some("demo")).unwrap();
        assert_eq!(pinned.name, "demo");
        let listed = discover_workspaces(&paths);
        assert_eq!(listed.workspaces.len(), 1);
        assert_eq!(listed.workspaces[0].name, "demo");
        assert_eq!(listed.workspaces[0].branch.as_deref(), Some("dev"));
        assert!(listed.workspaces[0].pinned);

        assert!(unpin_workspace(&paths, "demo").unwrap());
        let _ = fs::remove_dir_all(&base);
    }
}
