use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;

use serde::Serialize;

use crate::git_info::discover_repo;
use crate::paths::{
    canonicalize_clean, find_on_path, find_on_path_filtered, path_inside, VelmPaths,
};
use crate::ui::{display_safe, ColorMode, OutputFormat, Renderer, Tone};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Node,
    Python,
    Go,
    Rust,
}

impl Tool {
    pub fn key(self) -> &'static str {
        match self {
            Self::Node => "node",
            Self::Python => "python",
            Self::Go => "go",
            Self::Rust => "rust",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Node => "Node",
            Self::Python => "Python",
            Self::Go => "Go",
            Self::Rust => "Rust",
        }
    }

    pub fn prompt_label(self) -> &'static str {
        match self {
            Self::Node => "node",
            Self::Python => "py",
            Self::Go => "go",
            Self::Rust => "rust",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Evidence {
    pub value: String,
    pub kind: String,
    pub source: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ActiveRuntime {
    pub version: String,
    pub path: String,
    pub kind: &'static str,
}

#[derive(Debug, Clone, Serialize)]
pub struct ToolReport {
    pub selectors: Vec<Evidence>,
    pub selector: Option<Evidence>,
    pub selector_status: Option<String>,
    pub constraint: Option<Evidence>,
    pub constraint_status: Option<String>,
    pub active: Option<ActiveRuntime>,
    pub conflict: bool,
    pub missing: bool,
    pub mismatch: bool,
    pub prompt: String,
    pub state: String,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RepoReport {
    pub name: Option<String>,
    pub root: Option<String>,
    pub branch: Option<String>,
    pub detached: bool,
    pub commit: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PromptSummary {
    pub text: String,
    pub state: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ContextReport {
    pub schema_version: u32,
    pub cwd: String,
    pub root: String,
    pub repository: RepoReport,
    pub toolchains: BTreeMap<String, ToolReport>,
    pub prompt: PromptSummary,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContextFormat {
    Human,
    Plain,
    Json,
    PromptRecord,
}

impl ContextFormat {
    pub fn parse(value: &str) -> Result<Self, String> {
        match value.to_ascii_lowercase().as_str() {
            "human" => Ok(Self::Human),
            "plain" => Ok(Self::Plain),
            "json" => Ok(Self::Json),
            "prompt-record" => Ok(Self::PromptRecord),
            other => Err(format!("Unknown format: {other}")),
        }
    }
}

pub fn resolve_context(cwd_input: &Path, prompt_only: bool) -> Result<ContextReport, String> {
    if !cwd_input.is_dir() {
        return Err(format!("Not a directory: {}", cwd_input.display()));
    }
    let cwd_path = canonicalize_clean(cwd_input)
        .map_err(|_| format!("Cannot resolve directory: {}", cwd_input.display()))?;

    let (root_path, repository) = match discover_repo(&cwd_path, !prompt_only) {
        Some(info) => {
            let root_str = info.root.to_string_lossy().into_owned();
            let repo = RepoReport {
                name: Some(info.name),
                root: Some(root_str),
                branch: info.branch,
                detached: info.detached,
                commit: info.commit,
            };
            (info.root, repo)
        }
        None => (
            cwd_path.clone(),
            RepoReport {
                name: None,
                root: None,
                branch: None,
                detached: false,
                commit: None,
            },
        ),
    };

    let dirs = search_dirs(&cwd_path, &root_path);

    // Collect declarative metadata from files (fast, local I/O only).
    let (node_selectors, node_constraint) = collect_node(&dirs);
    let (mut py_selectors, py_constraint) = collect_python_files(&dirs);
    let (go_selectors, go_constraint) = collect_go(&dirs);
    let (rust_selectors, rust_constraint) = collect_rust(&dirs);

    let py_env = detect_python_env();
    let need_node = !node_selectors.is_empty() || node_constraint.is_some();
    let need_py_files = !py_selectors.is_empty() || py_constraint.is_some();
    let need_go = !go_selectors.is_empty() || go_constraint.is_some();
    let need_rust = !rust_selectors.is_empty() || rust_constraint.is_some();

    // Probe relevant active runtimes concurrently with strict offline guards.
    let (node_probe, py_probe, go_probe, rust_probe) = thread::scope(|scope| {
        let h_node = scope.spawn(move || {
            if need_node {
                probe_node()
            } else {
                None
            }
        });
        let py_env_ref = &py_env;
        let h_py = scope.spawn(move || {
            if need_py_files || py_env_ref.is_some() {
                probe_python(need_py_files, py_env_ref.as_ref())
            } else {
                None
            }
        });
        let h_go = scope.spawn(move || {
            if need_go {
                probe_go()
            } else {
                None
            }
        });
        let h_rust = scope.spawn(move || {
            if need_rust {
                probe_rust()
            } else {
                None
            }
        });
        (
            h_node.join().unwrap_or(None),
            h_py.join().unwrap_or(None),
            h_go.join().unwrap_or(None),
            h_rust.join().unwrap_or(None),
        )
    });

    // Attach active virtualenv/conda as explicit Python selector when PATH matches.
    let py_active = match py_probe {
        Some((path, version, in_env)) => {
            if in_env {
                if let Some((env_kind, env_root)) = &py_env {
                    push_safe_selector(
                        &mut py_selectors,
                        &version,
                        env_kind,
                        &env_root.to_string_lossy(),
                    );
                }
            }
            Some((path, version))
        }
        None => None,
    };

    // Keep deterministic declaration order for prompt parts (node, python, go, rust).
    let mut toolchains = BTreeMap::new();
    let mut prompt_parts = Vec::new();
    let mut prompt_state = "normal";

    for (tool, report) in [
        (
            Tool::Node,
            resolve_tool(Tool::Node, node_selectors, node_constraint, node_probe),
        ),
        (
            Tool::Python,
            resolve_tool(Tool::Python, py_selectors, py_constraint, py_active),
        ),
        (
            Tool::Go,
            resolve_tool(Tool::Go, go_selectors, go_constraint, go_probe),
        ),
        (
            Tool::Rust,
            resolve_tool(Tool::Rust, rust_selectors, rust_constraint, rust_probe),
        ),
    ] {
        if let Some(rep) = report {
            if !rep.prompt.is_empty() {
                prompt_parts.push(rep.prompt.clone());
            }
            if rep.state == "warning" {
                prompt_state = "warning";
            }
            toolchains.insert(tool.key().to_string(), rep);
        }
    }

    Ok(ContextReport {
        schema_version: 1,
        cwd: cwd_path.to_string_lossy().into_owned(),
        root: root_path.to_string_lossy().into_owned(),
        repository,
        toolchains,
        prompt: PromptSummary {
            text: prompt_parts.join("  "),
            state: prompt_state.to_string(),
        },
    })
}

fn search_dirs(cwd: &Path, root: &Path) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let mut cur = cwd;
    loop {
        dirs.push(cur.to_path_buf());
        if cur == root {
            break;
        }
        match cur.parent() {
            Some(parent) if parent != cur => cur = parent,
            _ => break,
        }
    }
    dirs
}

fn metadata_value_safe(value: &str) -> bool {
    let t = value.trim();
    !t.is_empty() && t.len() <= 256 && !t.chars().any(char::is_control)
}

fn push_safe_selector(list: &mut Vec<Evidence>, value: &str, kind: &str, source: &str) -> bool {
    let trimmed = value.trim();
    if metadata_value_safe(trimmed) {
        list.push(Evidence {
            value: trimmed.to_string(),
            kind: kind.to_string(),
            source: source.to_string(),
        });
        true
    } else {
        false
    }
}

fn first_value_line(path: &Path) -> Option<String> {
    let raw = fs::read_to_string(path).ok()?;
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        return Some(trimmed.to_string());
    }
    None
}

fn nearest_file(dirs: &[PathBuf], name: &str) -> Option<PathBuf> {
    dirs.iter().map(|d| d.join(name)).find(|p| p.is_file())
}

fn nearest_tool_versions(dirs: &[PathBuf], names: &[&str]) -> Option<Evidence> {
    for dir in dirs {
        let path = dir.join(".tool-versions");
        let Ok(raw) = fs::read_to_string(&path) else {
            continue;
        };
        for line in raw.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            let mut parts = trimmed.split_whitespace();
            let Some(k) = parts.next() else {
                continue;
            };
            let Some(v) = parts.next() else {
                continue;
            };
            if names.contains(&k) && metadata_value_safe(v) {
                return Some(Evidence {
                    value: v.to_string(),
                    kind: "tool-versions".to_string(),
                    source: path.to_string_lossy().into_owned(),
                });
            }
        }
    }
    None
}

fn toml_string_in_section(path: &Path, section: &str, key: &str) -> Option<String> {
    let raw = fs::read_to_string(path).ok()?;
    let doc: toml::Value = toml::from_str(&raw).ok()?;
    let val = doc.get(section)?.get(key)?.as_str()?;
    let trimmed = val.trim();
    if metadata_value_safe(trimmed) {
        Some(trimmed.to_string())
    } else {
        None
    }
}

fn nearest_mise(dirs: &[PathBuf], keys: &[&str]) -> Vec<Evidence> {
    for dir in dirs {
        let mut found = Vec::new();
        for fname in [".mise.toml", "mise.toml"] {
            let path = dir.join(fname);
            if !path.is_file() {
                continue;
            }
            for &key in keys {
                if let Some(val) = toml_string_in_section(&path, "tools", key) {
                    found.push(Evidence {
                        value: val,
                        kind: format!("mise:{key}"),
                        source: path.to_string_lossy().into_owned(),
                    });
                    break;
                }
            }
        }
        if !found.is_empty() {
            return found;
        }
    }
    Vec::new()
}

fn collect_node(dirs: &[PathBuf]) -> (Vec<Evidence>, Option<Evidence>) {
    let mut selectors = Vec::new();
    for (fname, kind) in [(".nvmrc", "nvmrc"), (".node-version", "node-version")] {
        if let Some(path) = nearest_file(dirs, fname) {
            if let Some(val) = first_value_line(&path) {
                push_safe_selector(&mut selectors, &val, kind, &path.to_string_lossy());
            }
        }
    }
    if let Some(ev) = nearest_tool_versions(dirs, &["node", "nodejs"]) {
        selectors.push(ev);
    }
    selectors.extend(nearest_mise(dirs, &["node", "nodejs"]));

    let mut constraint = None;
    for dir in dirs {
        let path = dir.join("package.json");
        let Ok(raw) = fs::read_to_string(&path) else {
            continue;
        };
        if !raw.contains("engines") && !raw.contains("devEngines") {
            continue;
        }
        let Ok(doc) = serde_json::from_str::<serde_json::Value>(&raw) else {
            continue;
        };
        let mut found_here = false;
        let src = path.to_string_lossy().into_owned();
        if let Some(rt) = doc.get("devEngines").and_then(|d| d.get("runtime")) {
            let items: Vec<&serde_json::Value> = match rt {
                serde_json::Value::Array(arr) => arr.iter().collect(),
                serde_json::Value::Object(_) => vec![rt],
                _ => Vec::new(),
            };
            for item in items {
                let is_node = item.get("name").and_then(|v| v.as_str()) == Some("node");
                if is_node {
                    if let Some(ver) = item.get("version").and_then(|v| v.as_str()) {
                        if push_safe_selector(&mut selectors, ver, "package-devEngines", &src) {
                            found_here = true;
                        }
                    }
                }
            }
        }
        if let Some(eng) = doc
            .get("engines")
            .and_then(|e| e.get("node"))
            .and_then(|v| v.as_str())
        {
            let trimmed = eng.trim();
            if trimmed != "*" && metadata_value_safe(trimmed) {
                constraint = Some(Evidence {
                    value: trimmed.to_string(),
                    kind: "package-engines".to_string(),
                    source: src,
                });
                found_here = true;
            }
        }
        if found_here {
            break;
        }
    }
    (selectors, constraint)
}

fn collect_python_files(dirs: &[PathBuf]) -> (Vec<Evidence>, Option<Evidence>) {
    let mut selectors = Vec::new();
    if let Some(path) = nearest_file(dirs, ".python-version") {
        if let Some(line) = first_value_line(&path) {
            if let Some(first_tok) = line.split_whitespace().next() {
                push_safe_selector(
                    &mut selectors,
                    first_tok,
                    "python-version",
                    &path.to_string_lossy(),
                );
            }
        }
    }
    if let Some(ev) = nearest_tool_versions(dirs, &["python"]) {
        selectors.push(ev);
    }
    selectors.extend(nearest_mise(dirs, &["python"]));

    let mut constraint = None;
    for dir in dirs {
        let path = dir.join("pyproject.toml");
        if !path.is_file() {
            continue;
        }
        if let Some(val) = toml_string_in_section(&path, "project", "requires-python") {
            constraint = Some(Evidence {
                value: val,
                kind: "pyproject-requires-python".to_string(),
                source: path.to_string_lossy().into_owned(),
            });
            break;
        }
    }
    (selectors, constraint)
}

fn detect_python_env() -> Option<(&'static str, PathBuf)> {
    if let Some(venv) = env::var_os("VIRTUAL_ENV") {
        let p = PathBuf::from(venv);
        if p.is_dir() {
            let real = canonicalize_clean(&p).unwrap_or(p);
            return Some(("virtualenv", real));
        }
    }
    if let Some(conda) = env::var_os("CONDA_PREFIX") {
        let is_base = env::var("CONDA_DEFAULT_ENV").ok().as_deref() == Some("base");
        let p = PathBuf::from(conda);
        if !is_base && p.is_dir() {
            let real = canonicalize_clean(&p).unwrap_or(p);
            return Some(("conda", real));
        }
    }
    None
}

fn collect_go(dirs: &[PathBuf]) -> (Vec<Evidence>, Option<Evidence>) {
    let mut selectors = Vec::new();
    if let Some(ev) = nearest_tool_versions(dirs, &["go", "golang"]) {
        selectors.push(ev);
    }
    selectors.extend(nearest_mise(dirs, &["go", "golang"]));

    let mut constraint = None;
    let project_file = nearest_file(dirs, "go.work").or_else(|| nearest_file(dirs, "go.mod"));
    if let Some(path) = project_file {
        if let Ok(raw) = fs::read_to_string(&path) {
            let src = path.to_string_lossy().into_owned();
            for line in raw.lines() {
                let no_comment = line.split("//").next().unwrap_or("");
                let mut parts = no_comment.split_whitespace();
                let Some(head) = parts.next() else {
                    continue;
                };
                let Some(val) = parts.next() else {
                    continue;
                };
                match head {
                    "toolchain" if val != "default" => {
                        push_safe_selector(&mut selectors, val, "go-toolchain", &src);
                    }
                    "go" if metadata_value_safe(val) => {
                        constraint = Some(Evidence {
                            value: val.to_string(),
                            kind: "go-directive".to_string(),
                            source: src.clone(),
                        });
                    }
                    _ => {}
                }
            }
        }
    }
    (selectors, constraint)
}

fn collect_rust(dirs: &[PathBuf]) -> (Vec<Evidence>, Option<Evidence>) {
    let mut selectors = Vec::new();
    if let Some(ev) = nearest_tool_versions(dirs, &["rust"]) {
        selectors.push(ev);
    }
    selectors.extend(nearest_mise(dirs, &["rust"]));

    // rustup proximity: rust-toolchain wins a same-directory tie over rust-toolchain.toml.
    let mut toolchain_file = None;
    for dir in dirs {
        let legacy = dir.join("rust-toolchain");
        if legacy.is_file() {
            toolchain_file = Some(legacy);
            break;
        }
        let toml_path = dir.join("rust-toolchain.toml");
        if toml_path.is_file() {
            toolchain_file = Some(toml_path);
            break;
        }
    }
    if let Some(path) = toolchain_file {
        let is_toml = path
            .file_name()
            .is_some_and(|n| n == "rust-toolchain.toml")
            || fs::read_to_string(&path)
                .ok()
                .is_some_and(|s| s.lines().any(|l| l.trim().starts_with("[toolchain]")));
        let val = if is_toml {
            toml_string_in_section(&path, "toolchain", "channel")
        } else {
            first_value_line(&path)
        };
        if let Some(v) = val {
            push_safe_selector(&mut selectors, &v, "rust-toolchain", &path.to_string_lossy());
        }
    }

    let mut constraint = None;
    for dir in dirs {
        let path = dir.join("Cargo.toml");
        if !path.is_file() {
            continue;
        }
        if let Some(val) = toml_string_in_section(&path, "package", "rust-version") {
            constraint = Some(Evidence {
                value: val,
                kind: "cargo-rust-version".to_string(),
                source: path.to_string_lossy().into_owned(),
            });
            break;
        }
    }
    (selectors, constraint)
}

fn offline_command(bin: &Path) -> Command {
    let mut cmd = Command::new(bin);
    cmd.env("MISE_OFFLINE", "true")
        .env("MISE_AUTO_INSTALL", "false")
        .env("MISE_NOT_FOUND_AUTO_INSTALL", "false")
        .env("MISE_EXEC_AUTO_INSTALL", "false")
        .env("MISE_NO_HOOKS", "1");
    cmd
}

fn probe_node() -> Option<(String, String)> {
    let bin = find_on_path("node")?;
    let out = offline_command(&bin).arg("--version").output().ok()?;
    let line = String::from_utf8_lossy(&out.stdout)
        .lines()
        .next()
        .unwrap_or("")
        .trim()
        .to_string();
    let ver = line.strip_prefix('v').unwrap_or(&line).trim().to_string();
    if metadata_value_safe(&ver) {
        Some((bin.to_string_lossy().into_owned(), ver))
    } else {
        None
    }
}

fn probe_python(
    need_probe: bool,
    py_env: Option<&(&'static str, PathBuf)>,
) -> Option<(String, String, bool)> {
    for name in ["python", "python3"] {
        let Some(candidate) = find_on_path_filtered(name, true) else {
            continue;
        };
        let real_parent = candidate
            .parent()
            .and_then(|p| canonicalize_clean(p).ok())
            .or_else(|| candidate.parent().map(Path::to_path_buf));
        let real_candidate = match (real_parent, candidate.file_name()) {
            (Some(parent), Some(fname)) => parent.join(fname),
            _ => candidate.clone(),
        };
        let in_env = py_env.is_some_and(|(_, root)| path_inside(&real_candidate, root));
        if !need_probe && !in_env {
            continue;
        }
        let Ok(out) = offline_command(&candidate).arg("--version").output() else {
            continue;
        };
        let stdout_line = String::from_utf8_lossy(&out.stdout)
            .lines()
            .next()
            .unwrap_or("")
            .trim()
            .to_string();
        let combined = if stdout_line.is_empty() {
            String::from_utf8_lossy(&out.stderr)
                .lines()
                .next()
                .unwrap_or("")
                .trim()
                .to_string()
        } else {
            stdout_line
        };
        let ver = combined
            .strip_prefix("Python")
            .map(str::trim)
            .unwrap_or("")
            .to_string();
        if metadata_value_safe(&ver) {
            return Some((candidate.to_string_lossy().into_owned(), ver, in_env));
        }
    }
    None
}

fn probe_go() -> Option<(String, String)> {
    let bin = find_on_path("go")?;
    let out = offline_command(&bin)
        .env("GOTOOLCHAIN", "local")
        .arg("version")
        .output()
        .ok()?;
    let line = String::from_utf8_lossy(&out.stdout)
        .lines()
        .next()
        .unwrap_or("")
        .to_string();
    for tok in line.split_whitespace() {
        if let Some(rest) = tok.strip_prefix("go") {
            if rest.chars().next().is_some_and(|c| c.is_ascii_digit()) && metadata_value_safe(rest)
            {
                return Some((bin.to_string_lossy().into_owned(), rest.to_string()));
            }
        }
    }
    None
}

fn probe_rust() -> Option<(String, String)> {
    let bin = find_on_path("rustc")?;
    let out = offline_command(&bin)
        .env("RUSTUP_AUTO_INSTALL", "0")
        .arg("--version")
        .output()
        .ok()?;
    let line = String::from_utf8_lossy(&out.stdout)
        .lines()
        .next()
        .unwrap_or("")
        .to_string();
    let mut parts = line.split_whitespace();
    if parts.next() == Some("rustc") {
        if let Some(ver) = parts.next() {
            if metadata_value_safe(ver) {
                return Some((bin.to_string_lossy().into_owned(), ver.to_string()));
            }
        }
    }
    None
}

fn normalize_selector(tool: Tool, value: &str) -> String {
    let v = value.trim();
    match tool {
        Tool::Node => match v.strip_prefix('v') {
            Some(rest) if rest.chars().next().is_some_and(|c| c.is_ascii_digit()) => {
                rest.to_string()
            }
            _ => v.to_string(),
        },
        Tool::Go => match v.strip_prefix("go") {
            Some(rest) if rest.chars().next().is_some_and(|c| c.is_ascii_digit()) => {
                rest.to_string()
            }
            _ => v.to_string(),
        },
        Tool::Python => v.strip_prefix("python-").unwrap_or(v).to_string(),
        Tool::Rust => v.to_string(),
    }
}

fn is_plain_dotted_version(s: &str) -> bool {
    let parts: Vec<&str> = s.split('.').collect();
    (1..=4).contains(&parts.len())
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
}

fn is_numeric_selector(tool: Tool, value: &str) -> bool {
    let norm = normalize_selector(tool, value);
    let (core, suffix) = match norm.find(['+', '-']) {
        Some(idx) => (&norm[..idx], Some(&norm[idx + 1..])),
        None => (norm.as_str(), None),
    };
    if !is_plain_dotted_version(core) {
        return false;
    }
    match suffix {
        None => true,
        Some(suf) => {
            !suf.is_empty()
                && suf
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
        }
    }
}

fn version_core(value: &str) -> &str {
    let v = value.trim();
    let v = match v.strip_prefix('v') {
        Some(r) if r.chars().next().is_some_and(|c| c.is_ascii_digit()) => r,
        _ => v,
    };
    let v = match v.strip_prefix("go") {
        Some(r) if r.chars().next().is_some_and(|c| c.is_ascii_digit()) => r,
        _ => v,
    };
    match v.find(['-', '+']) {
        Some(idx) => &v[..idx],
        None => v,
    }
}

fn version_parts(value: &str) -> [u64; 4] {
    let mut out = [0u64; 4];
    for (slot, part) in out.iter_mut().zip(version_core(value).split('.')) {
        *slot = part.parse::<u64>().unwrap_or(0);
    }
    out
}

fn version_ge(active: &str, minimum: &str) -> bool {
    version_parts(active) >= version_parts(minimum)
}

fn selector_compatible(tool: Tool, a: &str, b: &str) -> bool {
    let a_norm = normalize_selector(tool, a);
    let b_norm = normalize_selector(tool, b);
    if a_norm == b_norm {
        return true;
    }
    if is_numeric_selector(tool, &a_norm) && is_numeric_selector(tool, &b_norm) {
        return a_norm.starts_with(&format!("{b_norm}."))
            || b_norm.starts_with(&format!("{a_norm}."));
    }
    false
}

fn selectors_compatible(tool: Tool, a: &str, kind_a: &str, b: &str, kind_b: &str) -> bool {
    if selector_compatible(tool, a, b) {
        return true;
    }
    if tool == Tool::Go && is_numeric_selector(Tool::Go, a) && is_numeric_selector(Tool::Go, b) {
        let a_norm = normalize_selector(Tool::Go, a);
        let b_norm = normalize_selector(Tool::Go, b);
        if kind_a == "go-toolchain" && kind_b == "go-toolchain" {
            return true;
        }
        if kind_a == "go-toolchain" {
            return version_ge(&b_norm, &a_norm);
        }
        if kind_b == "go-toolchain" {
            return version_ge(&a_norm, &b_norm);
        }
    }
    false
}

fn selector_status(tool: Tool, selector: &str, kind: &str, active: &str) -> &'static str {
    if active.is_empty() || !is_numeric_selector(tool, selector) {
        return "unknown";
    }
    let ok = if tool == Tool::Go && kind == "go-toolchain" {
        version_ge(active, &normalize_selector(Tool::Go, selector))
    } else {
        selector_compatible(tool, active, selector)
    };
    if ok {
        "satisfied"
    } else {
        "mismatch"
    }
}

fn simple_minimum(tool: Tool, constraint: &str) -> Option<&str> {
    let raw = constraint.trim();
    if let Some(rest) = raw.strip_prefix(">=") {
        let min = rest.trim();
        if is_plain_dotted_version(min) {
            return Some(min);
        }
    }
    if matches!(tool, Tool::Go | Tool::Rust) && is_plain_dotted_version(raw) {
        return Some(raw);
    }
    None
}

fn constraint_status(tool: Tool, constraint: &str, active: &str) -> Option<&'static str> {
    if active.is_empty() {
        return None;
    }
    let raw = constraint.trim();
    if let Some(min) = simple_minimum(tool, raw) {
        return Some(if version_ge(active, min) {
            "satisfied"
        } else {
            "mismatch"
        });
    }
    if tool == Tool::Node && is_plain_dotted_version(raw) {
        return Some(if selector_compatible(Tool::Node, active, raw) {
            "satisfied"
        } else {
            "mismatch"
        });
    }
    Some("unknown")
}

fn constraint_prompt(tool: Tool, constraint: &str) -> String {
    let raw = constraint.trim();
    if let Some(min) = simple_minimum(tool, raw) {
        return format!("≥{min}");
    }
    if tool == Tool::Node && is_plain_dotted_version(raw) {
        return format!("{raw}.x");
    }
    raw.replace(">=", "≥").replace("<=", "≤")
}

fn short_active(tool: Tool, active: &str, selector: Option<&str>) -> String {
    let core = version_core(active);
    let count = match selector {
        Some(sel) if !sel.is_empty() && is_numeric_selector(tool, sel) => {
            normalize_selector(tool, sel).split('.').count().min(3)
        }
        _ => match tool {
            Tool::Node => 1,
            _ => 2,
        },
    };
    let parts: Vec<&str> = core.split('.').collect();
    match count {
        1 => (*parts.first().unwrap_or(&core)).to_string(),
        2 => format!(
            "{}.{}",
            parts.first().copied().unwrap_or("0"),
            parts.get(1).copied().unwrap_or("0")
        ),
        _ => format!(
            "{}.{}.{}",
            parts.first().copied().unwrap_or("0"),
            parts.get(1).copied().unwrap_or("0"),
            parts.get(2).copied().unwrap_or("0")
        ),
    }
}

fn resolve_tool(
    tool: Tool,
    selectors: Vec<Evidence>,
    constraint: Option<Evidence>,
    active_probe: Option<(String, String)>,
) -> Option<ToolReport> {
    if selectors.is_empty() && constraint.is_none() {
        return None;
    }

    let mut conflict = false;
    for (i, left) in selectors.iter().enumerate() {
        for right in &selectors[i + 1..] {
            if !selectors_compatible(tool, &left.value, &left.kind, &right.value, &right.kind) {
                conflict = true;
            }
        }
    }

    let mut selected: Option<Evidence> = None;
    if !selectors.is_empty() {
        let mut best = &selectors[0];
        for cand in &selectors {
            if !is_numeric_selector(tool, &cand.value) {
                continue;
            }
            if tool == Tool::Go {
                if best.kind == "go-toolchain" && cand.kind != "go-toolchain" {
                    best = cand;
                    continue;
                }
                let same_class = best.kind == cand.kind
                    || (best.kind != "go-toolchain" && cand.kind != "go-toolchain");
                if !same_class {
                    continue;
                }
            }
            if !is_numeric_selector(tool, &best.value) || cand.value.len() > best.value.len() {
                best = cand;
            }
        }
        selected = Some(best.clone());
    }

    let mut active_path = String::new();
    let mut active_ver = String::new();
    if let Some((path, ver)) = active_probe {
        if metadata_value_safe(&ver) {
            active_path = path;
            active_ver = ver;
        }
    }

    let mut note: Option<String> = None;
    if tool == Tool::Go && !active_ver.is_empty() {
        let go_mode = env::var("GOTOOLCHAIN")
            .ok()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "auto".to_string());
        if go_mode != "local" {
            if go_mode != "auto" {
                note = Some(format!(
                    "GOTOOLCHAIN={go_mode} can select a different Go toolchain; active runtime was not resolved to avoid automatic toolchain changes"
                ));
                active_ver.clear();
                active_path.clear();
            } else {
                let mut needed = String::new();
                for cand in &selectors {
                    if cand.kind == "go-toolchain" && is_numeric_selector(Tool::Go, &cand.value) {
                        let norm = normalize_selector(Tool::Go, &cand.value);
                        if needed.is_empty() || version_ge(&norm, &needed) {
                            needed = norm;
                        }
                    }
                }
                if let Some(c) = &constraint {
                    if let Some(min) = simple_minimum(Tool::Go, &c.value) {
                        if needed.is_empty() || version_ge(min, &needed) {
                            needed = min.to_string();
                        }
                    }
                }
                if !needed.is_empty() && !version_ge(&active_ver, &needed) {
                    note = Some(format!(
                        "local Go {active_ver} is older than project context; automatic toolchain selection may choose another installed or downloadable toolchain"
                    ));
                    active_ver.clear();
                    active_path.clear();
                }
            }
        }
    }

    let mut missing = false;
    let mut sel_mismatch = false;
    let mut con_mismatch = false;
    let mut sel_status: Option<String> = None;
    let mut con_status: Option<String> = None;

    if !conflict && note.is_none() {
        if let Some(sel) = &selected {
            if active_ver.is_empty() {
                missing = true;
            } else {
                let st = selector_status(tool, &sel.value, &sel.kind, &active_ver);
                if st == "mismatch" {
                    sel_mismatch = true;
                }
                sel_status = Some(st.to_string());
            }
        }
        if !active_ver.is_empty() {
            if let Some(c) = &constraint {
                if let Some(st) = constraint_status(tool, &c.value, &active_ver) {
                    if st == "mismatch" {
                        con_mismatch = true;
                    }
                    con_status = Some(st.to_string());
                }
            }
        }
    }

    let mismatch = sel_mismatch || con_mismatch;
    let label = tool.prompt_label();
    let mut state = "normal".to_string();
    let mut prompt = if conflict {
        state = "warning".to_string();
        format!("{label} !")
    } else if let Some(sel) = &selected {
        let sel_norm = normalize_selector(tool, &sel.value);
        if missing {
            state = "warning".to_string();
            format!("{label} {sel_norm} · missing")
        } else if sel_mismatch {
            state = "warning".to_string();
            format!(
                "{label} {} ≠ {sel_norm}",
                short_active(tool, &active_ver, Some(&sel.value))
            )
        } else if con_mismatch {
            state = "warning".to_string();
            let cval = constraint.as_ref().map(|c| c.value.as_str()).unwrap_or("");
            format!(
                "{label} {} < {}",
                short_active(tool, &active_ver, None),
                constraint_prompt(tool, cval)
            )
        } else {
            format!("{label} {sel_norm}")
        }
    } else if let Some(c) = &constraint {
        let cprompt = constraint_prompt(tool, &c.value);
        if con_mismatch {
            state = "warning".to_string();
            format!(
                "{label} {} < {cprompt}",
                short_active(tool, &active_ver, None)
            )
        } else {
            format!("{label} {cprompt}")
        }
    } else {
        String::new()
    };

    if note.is_some() {
        state = "warning".to_string();
        if !prompt.is_empty() {
            prompt.push_str(" · active?");
        }
    }

    let selector_out = if conflict { None } else { selected };
    let active_out = if active_ver.is_empty() {
        None
    } else {
        Some(ActiveRuntime {
            version: active_ver,
            path: active_path,
            kind: "path",
        })
    };

    Some(ToolReport {
        selectors,
        selector: selector_out,
        selector_status: sel_status,
        constraint,
        constraint_status: con_status,
        active: active_out,
        conflict,
        missing,
        mismatch,
        prompt,
        state,
        note,
    })
}

fn display_source(source: &str, root: &str) -> String {
    let src_p = Path::new(source);
    let root_p = Path::new(root);
    if path_inside(src_p, root_p) {
        if src_p == root_p {
            return ".".to_string();
        }
        if let Ok(rel) = src_p.strip_prefix(root_p) {
            return display_safe(&rel.to_string_lossy());
        }
    }
    display_safe(source)
}

pub fn render_context(
    report: &ContextReport,
    format: ContextFormat,
    color: ColorMode,
    paths: &VelmPaths,
    out: &mut impl Write,
) -> io::Result<()> {
    match format {
        ContextFormat::Json => {
            let s = serde_json::to_string(report)
                .map_err(|e| io::Error::other(e))?;
            writeln!(out, "{s}")
        }
        ContextFormat::PromptRecord => {
            writeln!(out, "{}\t{}", report.prompt.state, report.prompt.text)
        }
        ContextFormat::Plain => render_plain(report, out),
        ContextFormat::Human => {
            let renderer = Renderer::new(OutputFormat::Human, color, paths);
            render_human(report, &renderer, out)
        }
    }
}

fn render_plain(report: &ContextReport, out: &mut impl Write) -> io::Result<()> {
    writeln!(out, "context\tcwd\t{}", display_safe(&report.cwd))?;
    writeln!(out, "context\troot\t{}", display_safe(&report.root))?;
    writeln!(
        out,
        "repository\tname\t{}",
        display_safe(report.repository.name.as_deref().unwrap_or(""))
    )?;
    writeln!(
        out,
        "repository\tbranch\t{}",
        display_safe(report.repository.branch.as_deref().unwrap_or(""))
    )?;
    writeln!(out, "repository\tdetached\t{}", report.repository.detached)?;
    writeln!(
        out,
        "repository\tcommit\t{}",
        display_safe(report.repository.commit.as_deref().unwrap_or(""))
    )?;
    for tool in [Tool::Node, Tool::Python, Tool::Go, Tool::Rust] {
        let Some(rep) = report.toolchains.get(tool.key()) else {
            continue;
        };
        let name = tool.key();
        for ev in &rep.selectors {
            writeln!(
                out,
                "toolchain\t{name}\tselector\t{}\t{}\t{}",
                display_safe(&ev.value),
                display_safe(&ev.kind),
                display_safe(&ev.source)
            )?;
        }
        if let Some(c) = &rep.constraint {
            writeln!(
                out,
                "toolchain\t{name}\tconstraint\t{}\t{}\t{}",
                display_safe(&c.value),
                display_safe(&c.kind),
                display_safe(&c.source)
            )?;
        }
        if let Some(a) = &rep.active {
            writeln!(
                out,
                "toolchain\t{name}\tactive\t{}\tpath\t{}",
                display_safe(&a.version),
                display_safe(&a.path)
            )?;
        }
        if let Some(st) = &rep.selector_status {
            writeln!(
                out,
                "toolchain\t{name}\tselector_status\t{}\t\t",
                display_safe(st)
            )?;
        }
        if let Some(st) = &rep.constraint_status {
            writeln!(
                out,
                "toolchain\t{name}\tconstraint_status\t{}\t\t",
                display_safe(st)
            )?;
        }
        writeln!(out, "toolchain\t{name}\tconflict\t{}\t\t", rep.conflict)?;
        writeln!(out, "toolchain\t{name}\tmissing\t{}\t\t", rep.missing)?;
        writeln!(out, "toolchain\t{name}\tmismatch\t{}\t\t", rep.mismatch)?;
        writeln!(
            out,
            "toolchain\t{name}\tstate\t{}\t\t",
            display_safe(&rep.state)
        )?;
        if let Some(n) = &rep.note {
            writeln!(out, "toolchain\t{name}\tnote\t{}\t\t", display_safe(n))?;
        }
    }
    writeln!(out, "prompt\tstate\t{}", display_safe(&report.prompt.state))?;
    writeln!(out, "prompt\ttext\t{}", display_safe(&report.prompt.text))
}

fn render_human(
    report: &ContextReport,
    renderer: &Renderer,
    out: &mut impl Write,
) -> io::Result<()> {
    renderer.title(out, "context")?;
    writeln!(out)?;
    renderer.row(out, "Root", &display_safe(&report.root), Tone::Text)?;
    if let Some(name) = &report.repository.name {
        renderer.row(out, "Repository", &display_safe(name), Tone::Accent)?;
        if let Some(branch) = &report.repository.branch {
            renderer.row(out, "Branch", &display_safe(branch), Tone::Text)?;
        } else if let Some(commit) = &report.repository.commit {
            renderer.row(
                out,
                "Revision",
                &format!("detached@{}", display_safe(commit)),
                Tone::Warning,
            )?;
        }
    } else {
        renderer.row(out, "Repository", "(none)", Tone::Muted)?;
    }

    for tool in [Tool::Node, Tool::Python, Tool::Go, Tool::Rust] {
        let Some(rep) = report.toolchains.get(tool.key()) else {
            continue;
        };
        renderer.section(out, tool.title())?;
        let ref_ev = rep.selector.as_ref().or_else(|| rep.selectors.first());
        let ref_val = ref_ev.map(|e| e.value.as_str()).unwrap_or("");
        let ref_kind = ref_ev.map(|e| e.kind.as_str()).unwrap_or("");
        for (idx, ev) in rep.selectors.iter().enumerate() {
            let rel = if idx == 0 {
                "requested"
            } else if rep.conflict {
                "conflict"
            } else if selectors_compatible(tool, &ev.value, &ev.kind, ref_val, ref_kind) {
                "also"
            } else {
                "conflict"
            };
            let src = display_source(&ev.source, &report.root);
            let tone = if rel == "conflict" {
                Tone::Warning
            } else {
                Tone::Text
            };
            renderer.row(out, rel, &format!("{:<14} {src}", ev.value), tone)?;
        }
        if let Some(c) = &rep.constraint {
            let src = display_source(&c.source, &report.root);
            renderer.row(out, "requires", &format!("{:<14} {src}", c.value), Tone::Text)?;
        }
        if let Some(a) = &rep.active {
            let tone = if rep.mismatch {
                Tone::Warning
            } else {
                Tone::Success
            };
            renderer.row(
                out,
                "active",
                &format!("{:<14} {}", a.version, display_safe(&a.path)),
                tone,
            )?;
        }
        if rep.conflict {
            renderer.attention(
                out,
                false,
                "attention",
                "conflicting project selectors; no precedence was invented",
            )?;
        } else if rep.missing {
            renderer.attention(
                out,
                false,
                "attention",
                "selected runtime is not available on PATH",
            )?;
        } else if rep.mismatch {
            renderer.attention(
                out,
                false,
                "attention",
                "active runtime does not satisfy the project context",
            )?;
        } else if let Some(note) = &rep.note {
            renderer.attention(out, false, "attention", &display_safe(note))?;
        } else if rep.selector_status.as_deref() == Some("unknown") {
            renderer.row(
                out,
                "note",
                "selector compatibility was not evaluated for this syntax",
                Tone::Muted,
            )?;
        } else if rep.constraint_status.as_deref() == Some("unknown") {
            renderer.row(
                out,
                "note",
                "constraint compatibility was not evaluated for this syntax",
                Tone::Muted,
            )?;
        }
    }

    if report.toolchains.is_empty() {
        renderer.outcome(
            out,
            Tone::Muted,
            "No authoritative project runtime declarations found.",
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_comparison_handles_prefixes_and_segments() {
        assert!(version_ge("22.14.0", "22"));
        assert!(version_ge("go1.25.0", "1.24.1"));
        assert!(!version_ge("1.23.4", "1.24.1"));
        assert!(version_ge("3.12.0-rc1", "3.12"));
    }

    #[test]
    fn selector_compatibility_matches_prefix_and_go_toolchain() {
        assert!(selector_compatible(Tool::Node, "22.14.0", "22"));
        assert!(!selector_compatible(Tool::Node, "24.7.0", "20"));
        assert!(selectors_compatible(
            Tool::Go,
            "go1.24.1",
            "go-toolchain",
            "1.25.0",
            "tool-versions"
        ));
        assert!(!selectors_compatible(
            Tool::Go,
            "go1.24.1",
            "go-toolchain",
            "1.23.4",
            "tool-versions"
        ));
    }

    #[test]
    fn rejects_control_characters_in_metadata() {
        assert!(metadata_value_safe("22.14.0"));
        assert!(!metadata_value_safe("22\x1b]0;bad\x07"));
        assert!(!metadata_value_safe("   "));
    }
}
