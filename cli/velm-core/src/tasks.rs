use std::fs;
use std::io::{self, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Serialize;

use crate::git_info::discover_repo;
use crate::paths::{canonicalize_clean, find_on_path, path_inside, VelmPaths};
use crate::ui::{clean_text, display_safe, ColorMode, OutputFormat, Palette, Renderer, Tone};

#[derive(Debug, Clone, Serialize)]
pub struct TaskEntry {
    pub name: String,
    pub source: &'static str,
    pub command: String,
    pub description: String,
    pub file: String,
    pub dir: String,
    #[serde(skip_serializing)]
    pub program: String,
    #[serde(skip_serializing)]
    pub args: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TaskListReport {
    pub command: &'static str,
    pub root: String,
    pub tasks: Vec<TaskEntry>,
}

pub fn discover_tasks(cwd_input: &Path) -> Result<TaskListReport, String> {
    if !cwd_input.is_dir() {
        return Err(format!("Not a directory: {}", cwd_input.display()));
    }
    let cwd = canonicalize_clean(cwd_input)
        .map_err(|_| format!("Cannot resolve directory: {}", cwd_input.display()))?;
    let root = discover_repo(&cwd, false)
        .map(|r| r.root)
        .unwrap_or_else(|| cwd.clone());

    let dirs = walk_up(&cwd, &root);
    let mut tasks: Vec<TaskEntry> = Vec::new();

    if let Some(pkg) = nearest(&dirs, "package.json") {
        collect_package_json(&pkg, &mut tasks);
    }
    if let Some(mf) = nearest(&dirs, "Makefile").or_else(|| nearest(&dirs, "GNUmakefile")) {
        collect_makefile(&mf, &mut tasks);
    }
    if let Some(jf) = nearest(&dirs, "justfile")
        .or_else(|| nearest(&dirs, "Justfile"))
        .or_else(|| nearest(&dirs, ".justfile"))
    {
        collect_justfile(&jf, &mut tasks);
    }
    if let Some(cargo) = nearest(&dirs, "Cargo.toml") {
        collect_cargo(&cargo, &mut tasks);
    }
    if let Some(mise) = nearest(&dirs, "mise.toml").or_else(|| nearest(&dirs, ".mise.toml")) {
        collect_mise_tasks(&mise, &mut tasks);
    }
    if let Some(py) = nearest(&dirs, "pyproject.toml") {
        collect_pyproject_tasks(&py, &mut tasks);
    }

    Ok(TaskListReport {
        command: "run",
        root: root.to_string_lossy().into_owned(),
        tasks,
    })
}

fn walk_up(cwd: &Path, root: &Path) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let mut cur = cwd;
    loop {
        dirs.push(cur.to_path_buf());
        if cur == root {
            break;
        }
        match cur.parent() {
            Some(p) if p != cur => cur = p,
            _ => break,
        }
    }
    dirs
}

fn nearest(dirs: &[PathBuf], name: &str) -> Option<PathBuf> {
    dirs.iter().map(|d| d.join(name)).find(|p| p.is_file())
}

fn detect_node_pm(dir: &Path) -> (&'static str, &'static str, &'static [&'static str]) {
    if dir.join("pnpm-lock.yaml").is_file() {
        ("pnpm", "pnpm", &["run"])
    } else if dir.join("bun.lock").is_file() || dir.join("bun.lockb").is_file() {
        ("bun", "bun", &["run"])
    } else if dir.join("yarn.lock").is_file() {
        ("yarn", "yarn", &[])
    } else {
        ("npm", "npm", &["run"])
    }
}

fn format_display_command(program: &str, args: &[String]) -> String {
    if args.is_empty() {
        program.to_string()
    } else {
        format!("{program} {}", args.join(" "))
    }
}

fn collect_package_json(path: &Path, out: &mut Vec<TaskEntry>) {
    let Ok(raw) = fs::read_to_string(path) else {
        return;
    };
    let Ok(doc) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return;
    };
    let Some(scripts) = doc.get("scripts").and_then(|v| v.as_object()) else {
        return;
    };
    let dir = path.parent().unwrap_or(Path::new("."));
    let (source, prog, base_args) = detect_node_pm(dir);
    let file_str = path.to_string_lossy().into_owned();
    let dir_str = dir.to_string_lossy().into_owned();
    for (name, val) in scripts {
        if name.trim().is_empty() || name.chars().any(char::is_control) {
            continue;
        }
        if let Some(body) = val.as_str() {
            let mut args: Vec<String> = base_args.iter().map(|s| (*s).to_string()).collect();
            args.push(name.clone());
            let command = format_display_command(prog, &args);
            out.push(TaskEntry {
                name: name.clone(),
                source,
                command,
                description: clean_text(body),
                file: file_str.clone(),
                dir: dir_str.clone(),
                program: prog.to_string(),
                args,
            });
        }
    }
}

fn collect_makefile(path: &Path, out: &mut Vec<TaskEntry>) {
    let Ok(raw) = fs::read_to_string(path) else {
        return;
    };
    let dir = path.parent().unwrap_or(Path::new("."));
    let file_str = path.to_string_lossy().into_owned();
    let dir_str = dir.to_string_lossy().into_owned();

    for line in raw.lines() {
        if line.starts_with('\t') || line.starts_with(' ') || line.starts_with('#') {
            continue;
        }
        let Some((lhs, rhs)) = line.split_once(':') else {
            continue;
        };
        if rhs.starts_with('=') {
            continue;
        }
        let target = lhs.trim();
        if target.is_empty()
            || target.starts_with('.')
            || target.starts_with('_')
            || target.starts_with('-')
            || target.contains('%')
            || target.contains('$')
            || target.contains(' ')
        {
            continue;
        }
        let desc = rhs
            .split_once("##")
            .map(|(_, d)| clean_text(d.trim()))
            .unwrap_or_default();
        let args = vec![target.to_string()];
        out.push(TaskEntry {
            name: target.to_string(),
            source: "make",
            command: format!("make {target}"),
            description: desc,
            file: file_str.clone(),
            dir: dir_str.clone(),
            program: "make".to_string(),
            args,
        });
    }
}

fn collect_justfile(path: &Path, out: &mut Vec<TaskEntry>) {
    let Ok(raw) = fs::read_to_string(path) else {
        return;
    };
    let dir = path.parent().unwrap_or(Path::new("."));
    let file_str = path.to_string_lossy().into_owned();
    let dir_str = dir.to_string_lossy().into_owned();

    let mut pending_doc = String::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if let Some(comment) = trimmed.strip_prefix('#') {
            pending_doc = clean_text(comment.trim());
            continue;
        }
        if line.starts_with(' ') || line.starts_with('\t') || trimmed.is_empty() {
            if trimmed.is_empty() {
                pending_doc.clear();
            }
            continue;
        }
        if trimmed.starts_with("set ")
            || trimmed.starts_with("alias ")
            || trimmed.starts_with("export ")
            || trimmed.starts_with("import ")
            || trimmed.starts_with('[')
        {
            continue;
        }
        let Some((lhs, rhs)) = line.split_once(':') else {
            pending_doc.clear();
            continue;
        };
        if rhs.starts_with('=') {
            pending_doc.clear();
            continue;
        }
        let head = lhs.trim().trim_start_matches('@');
        let Some(name) = head.split_whitespace().next() else {
            pending_doc.clear();
            continue;
        };
        if name.is_empty() || name.starts_with('_') || name.starts_with('-') {
            pending_doc.clear();
            continue;
        }
        let args = vec![name.to_string()];
        out.push(TaskEntry {
            name: name.to_string(),
            source: "just",
            command: format!("just {name}"),
            description: std::mem::take(&mut pending_doc),
            file: file_str.clone(),
            dir: dir_str.clone(),
            program: "just".to_string(),
            args,
        });
    }
}

fn collect_cargo(path: &Path, out: &mut Vec<TaskEntry>) {
    let Ok(raw) = fs::read_to_string(path) else {
        return;
    };
    let Ok(doc) = toml::from_str::<toml::Value>(&raw) else {
        return;
    };
    let dir = path.parent().unwrap_or(Path::new("."));
    let file_str = path.to_string_lossy().into_owned();
    let dir_str = dir.to_string_lossy().into_owned();

    let is_workspace = doc.get("workspace").is_some();
    let specs: &[(&str, &[&str], &str)] = if is_workspace {
        &[
            ("build", &["build", "--workspace"], "Compile workspace crates"),
            ("test", &["test", "--workspace"], "Run workspace tests"),
            ("check", &["check", "--workspace"], "Type-check workspace"),
            (
                "clippy",
                &["clippy", "--workspace", "--all-targets", "--", "-D", "warnings"],
                "Run Clippy lints",
            ),
            ("fmt", &["fmt", "--check"], "Verify formatting"),
        ]
    } else {
        &[
            ("build", &["build"], "Compile crate"),
            ("test", &["test"], "Run unit and integration tests"),
            ("check", &["check"], "Type-check without codegen"),
            (
                "clippy",
                &["clippy", "--all-targets", "--", "-D", "warnings"],
                "Run Clippy lints",
            ),
            ("fmt", &["fmt", "--check"], "Verify formatting"),
        ]
    };
    for &(name, raw_args, desc) in specs {
        let args: Vec<String> = raw_args.iter().map(|s| (*s).to_string()).collect();
        let command = format_display_command("cargo", &args);
        out.push(TaskEntry {
            name: name.to_string(),
            source: "cargo",
            command,
            description: desc.to_string(),
            file: file_str.clone(),
            dir: dir_str.clone(),
            program: "cargo".to_string(),
            args,
        });
    }
}

fn collect_mise_tasks(path: &Path, out: &mut Vec<TaskEntry>) {
    let Ok(raw) = fs::read_to_string(path) else {
        return;
    };
    let Ok(doc) = toml::from_str::<toml::Value>(&raw) else {
        return;
    };
    let Some(table) = doc.get("tasks").and_then(|v| v.as_table()) else {
        return;
    };
    let dir = path.parent().unwrap_or(Path::new("."));
    let file_str = path.to_string_lossy().into_owned();
    let dir_str = dir.to_string_lossy().into_owned();

    for (name, val) in table {
        let desc = match val {
            toml::Value::String(s) => clean_text(s),
            toml::Value::Table(t) => t
                .get("description")
                .or_else(|| t.get("run"))
                .and_then(|v| v.as_str())
                .map(clean_text)
                .unwrap_or_default(),
            _ => String::new(),
        };
        let args = vec!["run".to_string(), name.clone()];
        out.push(TaskEntry {
            name: name.clone(),
            source: "mise",
            command: format!("mise run {name}"),
            description: desc,
            file: file_str.clone(),
            dir: dir_str.clone(),
            program: "mise".to_string(),
            args,
        });
    }
}

fn collect_pyproject_tasks(path: &Path, out: &mut Vec<TaskEntry>) {
    let Ok(raw) = fs::read_to_string(path) else {
        return;
    };
    let Ok(doc) = toml::from_str::<toml::Value>(&raw) else {
        return;
    };
    let dir = path.parent().unwrap_or(Path::new("."));
    let file_str = path.to_string_lossy().into_owned();
    let dir_str = dir.to_string_lossy().into_owned();

    if let Some(poe) = doc
        .get("tool")
        .and_then(|t| t.get("poe"))
        .and_then(|p| p.get("tasks"))
        .and_then(|v| v.as_table())
    {
        for (name, val) in poe {
            let desc = match val {
                toml::Value::String(s) => clean_text(s),
                toml::Value::Table(t) => t
                    .get("help")
                    .or_else(|| t.get("cmd"))
                    .and_then(|v| v.as_str())
                    .map(clean_text)
                    .unwrap_or_default(),
                _ => String::new(),
            };
            let args = vec![name.clone()];
            out.push(TaskEntry {
                name: name.clone(),
                source: "poe",
                command: format!("poe {name}"),
                description: desc,
                file: file_str.clone(),
                dir: dir_str.clone(),
                program: "poe".to_string(),
                args,
            });
        }
    }
}

pub fn resolve_task<'a>(
    tasks: &'a [TaskEntry],
    selector: &str,
) -> Result<&'a TaskEntry, String> {
    if let Some((want_src, want_name)) = selector.split_once(':') {
        let matches: Vec<&TaskEntry> = tasks
            .iter()
            .filter(|t| t.source == want_src && t.name == want_name)
            .collect();
        return match matches.as_slice() {
            [one] => Ok(one),
            [] => Err(format!(
                "No task '{want_name}' found under source '{want_src}'."
            )),
            _ => Err(format!("Multiple tasks matched '{selector}'.")),
        };
    }

    let matches: Vec<&TaskEntry> = tasks.iter().filter(|t| t.name == selector).collect();
    match matches.as_slice() {
        [one] => Ok(one),
        [] => Err(format!(
            "Unknown task: {selector}\nRun `velm run --list` to view available tasks."
        )),
        many => {
            let choices: Vec<String> = many
                .iter()
                .map(|t| format!("{}:{}", t.source, t.name))
                .collect();
            Err(format!(
                "Task '{selector}' exists in multiple sources ({}). Run `velm run {}`.",
                choices.join(", "),
                choices[0]
            ))
        }
    }
}

pub fn execute_task(
    paths: &VelmPaths,
    task: &TaskEntry,
    extra_args: &[String],
    quiet: bool,
) -> Result<i32, String> {
    // Resolve runner via PATH so Windows .cmd shims (npm.cmd, pnpm.cmd, yarn.cmd) execute directly without a shell.
    let program = find_on_path(&task.program)
        .ok_or_else(|| format!("Task runner '{}' is not available on PATH.", task.program))?;

    if !quiet {
        let r = Renderer::with_tty(
            OutputFormat::Human,
            ColorMode::Auto,
            io::stderr().is_terminal(),
            Palette::load(paths),
        );
        let display = if extra_args.is_empty() {
            task.command.clone()
        } else {
            format!("{} {}", task.command, extra_args.join(" "))
        };
        let mut stderr = io::stderr().lock();
        let _ = writeln!(
            stderr,
            "{}  {}",
            r.style(Tone::Accent, &format!("{} {}", r.glyphs.arrow, display)),
            r.style(Tone::Muted, &format!("({})", task.source))
        );
    }

    let mut cmd = Command::new(&program);
    cmd.args(&task.args);
    if !extra_args.is_empty() {
        if matches!(task.source, "npm" | "pnpm") {
            cmd.arg("--");
        }
        cmd.args(extra_args);
    }
    let status = cmd
        .current_dir(&task.dir)
        .status()
        .map_err(|e| format!("Failed to execute {}: {e}", task.program))?;
    Ok(status.code().unwrap_or(1))
}

fn rel_source(file: &str, root: &str) -> String {
    let fp = Path::new(file);
    let rp = Path::new(root);
    if path_inside(fp, rp) {
        if let Ok(rel) = fp.strip_prefix(rp) {
            return display_safe(&rel.to_string_lossy());
        }
    }
    display_safe(file)
}

pub fn render_task_list(
    report: &TaskListReport,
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
            writeln!(out, "meta\troot\t{}", display_safe(&report.root))?;
            for t in &report.tasks {
                writeln!(
                    out,
                    "task\t{}\t{}\t{}\t{}\t{}",
                    t.source,
                    clean_text(&t.name),
                    clean_text(&t.command),
                    clean_text(&t.description),
                    rel_source(&t.file, &report.root)
                )?;
            }
            Ok(())
        }
        OutputFormat::Human => {
            let r = Renderer::new(OutputFormat::Human, color, paths);
            r.title(out, "run")?;
            r.meta(out, &display_safe(&report.root))?;
            if report.tasks.is_empty() {
                return r.outcome(out, Tone::Muted, "No project tasks found.");
            }
            let mut last_src = "";
            for t in &report.tasks {
                if t.source != last_src {
                    r.section(
                        out,
                        &format!("{} ({})", t.source, rel_source(&t.file, &report.root)),
                    )?;
                    last_src = t.source;
                }
                let val = if t.description.is_empty() {
                    t.command.clone()
                } else {
                    format!("{}  · {}", t.command, t.description)
                };
                r.row(out, &t.name, &val, Tone::Text)?;
            }
            writeln!(out)?;
            r.hint(out, "velm run <task> · velm run <source>:<task>")
        }
    }
}

pub fn render_task_dry_run(
    task: &TaskEntry,
    format: OutputFormat,
    color: ColorMode,
    paths: &VelmPaths,
    out: &mut impl Write,
) -> io::Result<()> {
    match format {
        OutputFormat::Json => {
            let s = serde_json::to_string(task).map_err(io::Error::other)?;
            writeln!(out, "{s}")
        }
        OutputFormat::Plain => writeln!(
            out,
            "run\tdry-run\t{}\t{}\t{}\t{}",
            task.source, task.name, task.command, task.dir
        ),
        OutputFormat::Human => {
            let r = Renderer::new(OutputFormat::Human, color, paths);
            r.title(out, "run")?;
            r.row(
                out,
                "Task",
                &format!("{}:{}", task.source, task.name),
                Tone::Accent,
            )?;
            r.row(out, "Command", &task.command, Tone::Text)?;
            r.row(out, "Directory", &task.dir, Tone::Muted)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn discovers_package_json_makefile_and_disambiguates() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("velm-tasks-{nanos}"));
        fs::create_dir_all(dir.join(".git")).unwrap();
        fs::write(dir.join("pnpm-lock.yaml"), "").unwrap();
        fs::write(
            dir.join("package.json"),
            r#"{"scripts":{"dev":"vite","test":"vitest"}}"#,
        )
        .unwrap();
        fs::write(
            dir.join("Makefile"),
            ".PHONY: test lint\ntest: ## Run backend tests\n\tpytest\nlint:\n\truff check\n",
        )
        .unwrap();

        let report = discover_tasks(&dir).unwrap();
        assert!(report.tasks.iter().any(|t| t.source == "pnpm" && t.name == "dev"));
        assert!(report.tasks.iter().any(|t| t.source == "make" && t.name == "lint"));
        let dev = resolve_task(&report.tasks, "dev").unwrap();
        assert_eq!(dev.program, "pnpm");
        assert_eq!(dev.args, vec!["run", "dev"]);
        // `test` exists in both pnpm and make -> must refuse silent guess!
        assert!(resolve_task(&report.tasks, "test").is_err());
        assert_eq!(
            resolve_task(&report.tasks, "make:test").unwrap().command,
            "make test"
        );
        assert_eq!(
            resolve_task(&report.tasks, "pnpm:test").unwrap().command,
            "pnpm run test"
        );

        let _ = fs::remove_dir_all(&dir);
    }
}
