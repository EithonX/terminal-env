use std::env;
use std::fs;
use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use lexopt::prelude::*;

use velm_core::backup::{create_backup, render_backup, BackupFormat};
use velm_core::context::{render_context, resolve_context, ContextFormat};
use velm_core::deps::{collect_deps_status, render_deps_status, render_deps_sync, run_deps_sync};
use velm_core::diff::{collect_diff, render_diff};
use velm_core::doctor::{render_doctor, run_doctor};
use velm_core::jsonc;
use velm_core::keys::{collect_keys, render_keys};
use velm_core::lifecycle::{run_rollback, run_update, RollbackOpts, UpdateOpts};
use velm_core::paths::VelmPaths;
use velm_core::ssh::{connect_ssh, discover_hosts, render_ssh_list, render_ssh_sync, sync_remote};
use velm_core::status::{collect_status, render_status};
use velm_core::tasks::{discover_tasks, execute_task, render_task_dry_run, render_task_list, resolve_task};
use velm_core::theme::{
    self, apply_theme, atomic_write, audit_theme, list_catalog, load_manifest, render_applied,
    render_audits, render_list, render_status as render_theme_status, resolve_auto_theme_name,
    resolve_theme_file,
};
use velm_core::ui::{ColorMode, OutputFormat};
use velm_core::version::{collect_version, format_compact, render_version};
use velm_tui::{run_ui, UiAction, UiTab};
use velm_core::ws::{discover_workspaces, open_workspace, pin_workspace, render_workspace_list, render_workspace_open, trust_workspace, unpin_workspace, untrust_workspace};

const ROOT_HELP: &str = "\
velm

Usage
  velm <command> [options]

Commands
  ui          Open interactive command palette & live Theme Studio (Alt+V)
  status      Show workbench overview, theme, and active workspace
  doctor      Check the environment
  update      Update managed configuration
  deps        Inspect or synchronize dependencies
  context     Explain project context and toolchains
  ws          Discover, pin, and switch project workspaces
  ssh         Launch SSH hosts with guardrails and sync remote preferences
  run         Discover and execute repository tasks
  diff        Inspect drift in managed configuration files
  backup      Create a manual backup
  rollback    Restore a previous managed revision
  theme       Inspect, audit, auto-match, or switch the active color theme
  keys        Show environment-aware daily keybindings
  version     Show installed release and source identity

Run `velm <command> --help` for details.";

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err((code, msg)) => {
            if !msg.is_empty() {
                eprintln!("{msg}");
            }
            ExitCode::from(code)
        }
    }
}

type CmdResult = Result<ExitCode, (u8, String)>;

fn usage_err(msg: impl Into<String>) -> (u8, String) {
    (2, msg.into())
}

fn run() -> CmdResult {
    let mut raw_args: Vec<String> = env::args().skip(1).collect();
    if raw_args.is_empty() {
        println!("{ROOT_HELP}");
        return Ok(ExitCode::SUCCESS);
    }

    let first = raw_args.remove(0);
    match first.as_str() {
        "-h" | "--help" | "help" => {
            println!("{ROOT_HELP}");
            Ok(ExitCode::SUCCESS)
        }
        "-V" | "--version" => {
            let paths = VelmPaths::resolve().map_err(|e| usage_err(e.to_string()))?;
            println!("{}", format_compact(&paths));
            Ok(ExitCode::SUCCESS)
        }
        "ui" => cmd_ui(raw_args),
        "status" => cmd_status(raw_args),
        "doctor" => cmd_doctor(raw_args),
        "deps" => cmd_deps(raw_args),
        "context" => cmd_context(raw_args),
        "ws" => cmd_ws(raw_args),
        "ssh" => cmd_ssh(raw_args),
        "run" => cmd_run(raw_args),
        "diff" => cmd_diff(raw_args),
        "backup" => cmd_backup(raw_args),
        "update" => cmd_update(raw_args),
        "rollback" => cmd_rollback(raw_args),
        "theme" => cmd_theme(raw_args),
        "keys" => cmd_keys(raw_args),
        "version" => cmd_version(raw_args),
        "wt" => cmd_wt(raw_args),
        other => Err(usage_err(format!(
            "Unknown command: {other}\nRun 'velm --help' for usage."
        ))),
    }
}

struct StandardOpts {
    format: OutputFormat,
    color: ColorMode,
    quiet: bool,
    help: bool,
}

fn parse_standard_opts(args: Vec<String>) -> Result<StandardOpts, (u8, String)> {
    let mut format = OutputFormat::Human;
    let mut color = ColorMode::Auto;
    let mut quiet = false;
    let mut parser = lexopt::Parser::from_args(args);

    while let Some(arg) = parser.next().map_err(|e| usage_err(e.to_string()))? {
        match arg {
            Short('h') | Long("help") => {
                return Ok(StandardOpts {
                    format,
                    color,
                    quiet,
                    help: true,
                });
            }
            Long("quiet") => quiet = true,
            Long("format") => {
                let val = parser
                    .value()
                    .map_err(|_| usage_err("Missing value for --format."))?;
                format = OutputFormat::parse(&val.to_string_lossy()).map_err(usage_err)?;
            }
            Long("color") => {
                let val = parser
                    .value()
                    .map_err(|_| usage_err("Missing value for --color."))?;
                color = ColorMode::parse(&val.to_string_lossy()).map_err(usage_err)?;
            }
            other => return Err(usage_err(format!("Unknown option: {}", other.unexpected()))),
        }
    }

    Ok(StandardOpts {
        format,
        color,
        quiet,
        help: false,
    })
}

fn cmd_doctor(args: Vec<String>) -> CmdResult {
    let mut quick = false;
    let mut verbose = false;
    let mut quiet = false;
    let mut format = OutputFormat::Human;
    let mut color = ColorMode::Auto;
    let mut parser = lexopt::Parser::from_args(args);

    while let Some(arg) = parser.next().map_err(|e| usage_err(e.to_string()))? {
        match arg {
            Short('h') | Long("help") => {
                println!(
                    "Usage: velm doctor [options]\n       velm-doctor [options]\n\n\
Options:\n  --quick                 Skip slower checks.\n  --format human|plain|json\n  \
--color auto|always|never\n  --verbose               Show every successful check in human output.\n  \
--quiet                 Print nothing; use the exit status only.\n  -h, --help              Show this help."
                );
                return Ok(ExitCode::SUCCESS);
            }
            Long("quick") => quick = true,
            Long("verbose") => verbose = true,
            Long("quiet") => quiet = true,
            Long("format") => {
                let val = parser
                    .value()
                    .map_err(|_| usage_err("Missing value for --format."))?;
                format = OutputFormat::parse(&val.to_string_lossy()).map_err(usage_err)?;
            }
            Long("color") => {
                let val = parser
                    .value()
                    .map_err(|_| usage_err("Missing value for --color."))?;
                color = ColorMode::parse(&val.to_string_lossy()).map_err(usage_err)?;
            }
            other => return Err(usage_err(format!("Unknown option: {}", other.unexpected()))),
        }
    }

    let paths = VelmPaths::resolve().map_err(|e| usage_err(e.to_string()))?;
    let report = run_doctor(&paths, quick);
    if !quiet {
        let mut stdout = io::stdout().lock();
        render_doctor(&report, format, color, verbose, &paths, &mut stdout)
            .map_err(|e| (1, e.to_string()))?;
    }
    if report.summary.failure > 0 {
        Ok(ExitCode::from(1))
    } else {
        Ok(ExitCode::SUCCESS)
    }
}

fn cmd_deps(args: Vec<String>) -> CmdResult {
    let mut action: Option<String> = None;
    let mut dry_run = false;
    let mut verbose = false;
    let mut quiet = false;
    let mut format = OutputFormat::Human;
    let mut color = ColorMode::Auto;
    let mut parser = lexopt::Parser::from_args(args);

    while let Some(arg) = parser.next().map_err(|e| usage_err(e.to_string()))? {
        match arg {
            Short('h') | Long("help") => {
                println!(
                    "Usage: velm deps [status|sync] [options]\n       velm-deps [status|sync] [options]\n\n\
Actions:\n  status                   Compare managed dependencies with versions.env.\n  \
sync                     Reconcile dependencies without updating repo source.\n\n\
Options:\n  --dry-run                Show sync work without changing dependencies.\n  \
--format human|plain|json\n  --color auto|always|never\n  \
--verbose                Show matching dependencies in human status output.\n  \
--quiet                  Print no result output.\n  -h, --help               Show this help."
                );
                return Ok(ExitCode::SUCCESS);
            }
            Long("dry-run") => dry_run = true,
            Long("verbose") => verbose = true,
            Long("quiet") => quiet = true,
            Long("format") => {
                let val = parser
                    .value()
                    .map_err(|_| usage_err("Missing value for --format."))?;
                format = OutputFormat::parse(&val.to_string_lossy()).map_err(usage_err)?;
            }
            Long("color") => {
                let val = parser
                    .value()
                    .map_err(|_| usage_err("Missing value for --color."))?;
                color = ColorMode::parse(&val.to_string_lossy()).map_err(usage_err)?;
            }
            Value(v) => {
                let s = v.to_string_lossy().into_owned();
                if s == "help" {
                    return cmd_deps(vec!["--help".to_string()]);
                }
                let normalized = match s.as_str() {
                    "status" | "check" => "status",
                    "sync" => "sync",
                    other => return Err(usage_err(format!("Unexpected argument: {other}"))),
                };
                if action.is_some() {
                    return Err(usage_err(format!("Unexpected argument: {s}")));
                }
                action = Some(normalized.to_string());
            }
            other => return Err(usage_err(format!("Unknown option: {}", other.unexpected()))),
        }
    }

    let chosen = action.as_deref().unwrap_or("status");
    if dry_run && chosen != "sync" {
        return Err(usage_err("--dry-run is only valid with sync."));
    }

    let paths = VelmPaths::resolve().map_err(|e| usage_err(e.to_string()))?;
    if chosen == "status" {
        let report = collect_deps_status(&paths).map_err(usage_err)?;
        if !quiet {
            let mut stdout = io::stdout().lock();
            render_deps_status(&report, format, color, verbose, &paths, &mut stdout)
                .map_err(|e| (1, e.to_string()))?;
        }
        if report.summary.mismatch > 0 || report.summary.pending {
            Ok(ExitCode::from(1))
        } else {
            Ok(ExitCode::SUCCESS)
        }
    } else {
        let report = run_deps_sync(&paths, dry_run, quiet).map_err(|e| (1, e))?;
        if !quiet {
            let mut stdout = io::stdout().lock();
            render_deps_sync(&report, format, color, &paths, &mut stdout)
                .map_err(|e| (1, e.to_string()))?;
        }
        Ok(ExitCode::SUCCESS)
    }
}

fn cmd_backup(args: Vec<String>) -> CmdResult {
    let mut with_history = false;
    let mut format = BackupFormat::Path;
    let mut color = ColorMode::Auto;
    let mut quiet = false;
    let mut parser = lexopt::Parser::from_args(args);

    while let Some(arg) = parser.next().map_err(|e| usage_err(e.to_string()))? {
        match arg {
            Short('h') | Long("help") => {
                println!(
                    "Usage: velm backup [options]\n       velm-backup [options]\n\n\
Options:\n  --with-history          Include managed shell/history data.\n  \
--format human|plain|json\n  --color auto|always|never\n  \
--quiet                 Print no result output.\n  -h, --help              Show this help.\n\n\
Without --format, stdout remains the created archive path for compatibility."
                );
                return Ok(ExitCode::SUCCESS);
            }
            Long("with-history") => with_history = true,
            Long("quiet") => quiet = true,
            Long("format") => {
                let val = parser
                    .value()
                    .map_err(|_| usage_err("Missing value for --format."))?;
                format = BackupFormat::parse(&val.to_string_lossy()).map_err(usage_err)?;
            }
            Long("color") => {
                let val = parser
                    .value()
                    .map_err(|_| usage_err("Missing value for --color."))?;
                color = ColorMode::parse(&val.to_string_lossy()).map_err(usage_err)?;
            }
            other => return Err(usage_err(format!("Unknown option: {}", other.unexpected()))),
        }
    }

    let paths = VelmPaths::resolve().map_err(|e| usage_err(e.to_string()))?;
    let report = create_backup(&paths, with_history)?;
    if !quiet {
        let mut stdout = io::stdout().lock();
        render_backup(&report, format, color, &paths, &mut stdout)
            .map_err(|e| (1, e.to_string()))?;
    }
    Ok(ExitCode::SUCCESS)
}

fn cmd_update(args: Vec<String>) -> CmdResult {
    let mut opts = UpdateOpts {
        check_only: false,
        remote: None,
        branch: None,
        format: OutputFormat::Human,
        color: ColorMode::Auto,
        quiet: false,
    };
    let mut parser = lexopt::Parser::from_args(args);

    while let Some(arg) = parser.next().map_err(|e| usage_err(e.to_string()))? {
        match arg {
            Short('h') | Long("help") => {
                println!(
                    "Usage: velm update [options]\n       velm-update [options]\n\n\
Options:\n  --check                 Check for a source update without applying it.\n  \
--remote NAME           Use a specific configured Git remote.\n  \
--branch NAME           Use a specific branch.\n  --format human|plain|json\n  \
--color auto|always|never\n  --quiet                 Print no result output.\n  \
-h, --help              Show this help."
                );
                return Ok(ExitCode::SUCCESS);
            }
            Long("check") => opts.check_only = true,
            Long("quiet") => opts.quiet = true,
            Long("remote") => {
                let val = parser
                    .value()
                    .map_err(|_| usage_err("Missing value for --remote."))?;
                opts.remote = Some(val.to_string_lossy().into_owned());
            }
            Long("branch") => {
                let val = parser
                    .value()
                    .map_err(|_| usage_err("Missing value for --branch."))?;
                opts.branch = Some(val.to_string_lossy().into_owned());
            }
            Long("format") => {
                let val = parser
                    .value()
                    .map_err(|_| usage_err("Missing value for --format."))?;
                opts.format = OutputFormat::parse(&val.to_string_lossy()).map_err(usage_err)?;
            }
            Long("color") => {
                let val = parser
                    .value()
                    .map_err(|_| usage_err("Missing value for --color."))?;
                opts.color = ColorMode::parse(&val.to_string_lossy()).map_err(usage_err)?;
            }
            other => return Err(usage_err(format!("Unknown option: {}", other.unexpected()))),
        }
    }

    let paths = VelmPaths::resolve().map_err(|e| usage_err(e.to_string()))?;
    let mut stdout = io::stdout().lock();
    run_update(&paths, &opts, &mut stdout)?;
    Ok(ExitCode::SUCCESS)
}

fn cmd_rollback(args: Vec<String>) -> CmdResult {
    let mut opts = RollbackOpts {
        yes: false,
        dry_run: false,
        format: OutputFormat::Human,
        color: ColorMode::Auto,
        quiet: false,
    };
    let mut parser = lexopt::Parser::from_args(args);

    while let Some(arg) = parser.next().map_err(|e| usage_err(e.to_string()))? {
        match arg {
            Short('h') | Long("help") => {
                println!(
                    "Usage: velm rollback [options]\n       velm-rollback [options]\n\n\
Options:\n  --yes                    Skip interactive confirmation.\n  \
--dry-run                Show the rollback target without changing anything.\n  \
--format human|plain|json\n  --color auto|always|never\n  \
--quiet                  Print no result output; requires --yes to apply.\n  \
-h, --help               Show this help."
                );
                return Ok(ExitCode::SUCCESS);
            }
            Long("yes") => opts.yes = true,
            Long("dry-run") => opts.dry_run = true,
            Long("quiet") => opts.quiet = true,
            Long("format") => {
                let val = parser
                    .value()
                    .map_err(|_| usage_err("Missing value for --format."))?;
                opts.format = OutputFormat::parse(&val.to_string_lossy()).map_err(usage_err)?;
            }
            Long("color") => {
                let val = parser
                    .value()
                    .map_err(|_| usage_err("Missing value for --color."))?;
                opts.color = ColorMode::parse(&val.to_string_lossy()).map_err(usage_err)?;
            }
            other => return Err(usage_err(format!("Unknown option: {}", other.unexpected()))),
        }
    }

    let paths = VelmPaths::resolve().map_err(|e| usage_err(e.to_string()))?;
    let mut stdout = io::stdout().lock();
    run_rollback(&paths, &opts, &mut stdout)?;
    Ok(ExitCode::SUCCESS)
}

fn cmd_run(args: Vec<String>) -> CmdResult {
    // Split on `--` so extra arguments pass cleanly to the underlying task.
    let mut pre_args: Vec<String> = Vec::new();
    let mut extra_args: Vec<String> = Vec::new();
    let mut seen_sep = false;
    for a in args {
        if !seen_sep && a == "--" {
            seen_sep = true;
            continue;
        }
        if seen_sep {
            extra_args.push(a);
        } else {
            pre_args.push(a);
        }
    }

    let mut list_only = false;
    let mut dry_run = false;
    let mut quiet = false;
    let mut format = OutputFormat::Human;
    let mut color = ColorMode::Auto;
    let mut cwd: Option<PathBuf> = None;
    let mut task_selector: Option<String> = None;
    let mut parser = lexopt::Parser::from_args(pre_args);

    while let Some(arg) = parser.next().map_err(|e| usage_err(e.to_string()))? {
        match arg {
            Short('h') | Long("help") => {
                println!(
                    "Usage: velm run [task] [options] [-- <task args...>]\n\n\
Discovers repository tasks from package.json, Makefile, justfile, Cargo.toml, mise.toml, and pyproject.toml.\n\n\
Options:\n  --list                  List discovered tasks without executing.\n  \
--dry-run               Show the resolved command without running it.\n  \
--cwd PATH              Inspect/run tasks from PATH.\n  --format human|plain|json\n  \
--color auto|always|never\n  --quiet                 Suppress command echo banner.\n  \
-h, --help              Show this help."
                );
                return Ok(ExitCode::SUCCESS);
            }
            Long("list") | Short('l') => list_only = true,
            Long("dry-run") => dry_run = true,
            Long("quiet") => quiet = true,
            Long("cwd") => {
                let val = parser
                    .value()
                    .map_err(|_| usage_err("Missing value for --cwd."))?;
                cwd = Some(PathBuf::from(val));
            }
            Long("format") => {
                let val = parser
                    .value()
                    .map_err(|_| usage_err("Missing value for --format."))?;
                format = OutputFormat::parse(&val.to_string_lossy()).map_err(usage_err)?;
            }
            Long("color") => {
                let val = parser
                    .value()
                    .map_err(|_| usage_err("Missing value for --color."))?;
                color = ColorMode::parse(&val.to_string_lossy()).map_err(usage_err)?;
            }
            Value(v) => {
                let s = v.to_string_lossy().into_owned();
                if task_selector.is_none() {
                    task_selector = Some(s);
                } else {
                    extra_args.push(s);
                }
            }
            other => return Err(usage_err(format!("Unknown option: {}", other.unexpected()))),
        }
    }

    let paths = VelmPaths::resolve().map_err(|e| usage_err(e.to_string()))?;
    let target_cwd = match cwd {
        Some(p) => p,
        None => env::current_dir().map_err(|e| usage_err(format!("Cannot read cwd: {e}")))?,
    };
    let report = discover_tasks(&target_cwd).map_err(usage_err)?;

    if list_only || task_selector.is_none() {
        if !quiet {
            let mut stdout = io::stdout().lock();
            render_task_list(&report, format, color, &paths, &mut stdout)
                .map_err(|e| (1, e.to_string()))?;
        }
        return Ok(ExitCode::SUCCESS);
    }

    let selector = task_selector.as_deref().unwrap_or("");
    let task = resolve_task(&report.tasks, selector).map_err(usage_err)?;
    if dry_run {
        if !quiet {
            let mut stdout = io::stdout().lock();
            render_task_dry_run(task, format, color, &paths, &mut stdout)
                .map_err(|e| (1, e.to_string()))?;
        }
        return Ok(ExitCode::SUCCESS);
    }

    let code = execute_task(task, &extra_args, quiet).map_err(|e| (1, e))?;
    Ok(ExitCode::from(code as u8))
}

fn cmd_diff(args: Vec<String>) -> CmdResult {
    let mut show_all = false;
    let mut stat_only = false;
    let mut quiet = false;
    let mut format = OutputFormat::Human;
    let mut color = ColorMode::Auto;
    let mut parser = lexopt::Parser::from_args(args);

    while let Some(arg) = parser.next().map_err(|e| usage_err(e.to_string()))? {
        match arg {
            Short('h') | Long("help") => {
                println!(
                    "Usage: velm diff [options]\n\n\
Inspects managed static files in HOME against the installed velm source.\n\
Theme-generated surfaces and local.* overrides are excluded.\n\n\
Options:\n  --stat                  Show file-level summary without line diffs.\n  \
--all                   Include clean files in output.\n  --format human|plain|json\n  \
--color auto|always|never\n  --quiet                 Print nothing; exit 1 if drift exists.\n  \
-h, --help              Show this help."
                );
                return Ok(ExitCode::SUCCESS);
            }
            Long("all") => show_all = true,
            Long("stat") => stat_only = true,
            Long("quiet") => quiet = true,
            Long("format") => {
                let val = parser
                    .value()
                    .map_err(|_| usage_err("Missing value for --format."))?;
                format = OutputFormat::parse(&val.to_string_lossy()).map_err(usage_err)?;
            }
            Long("color") => {
                let val = parser
                    .value()
                    .map_err(|_| usage_err("Missing value for --color."))?;
                color = ColorMode::parse(&val.to_string_lossy()).map_err(usage_err)?;
            }
            other => return Err(usage_err(format!("Unknown option: {}", other.unexpected()))),
        }
    }

    let paths = VelmPaths::resolve().map_err(|e| usage_err(e.to_string()))?;
    let report = collect_diff(&paths, !stat_only).map_err(usage_err)?;
    if !quiet {
        let mut stdout = io::stdout().lock();
        render_diff(&report, format, color, show_all, stat_only, &paths, &mut stdout)
            .map_err(|e| (1, e.to_string()))?;
    }
    if report.summary.modified > 0 || report.summary.missing > 0 {
        Ok(ExitCode::from(1))
    } else {
        Ok(ExitCode::SUCCESS)
    }
}

fn cmd_context(args: Vec<String>) -> CmdResult {
    let mut format = ContextFormat::Human;
    let mut color = ColorMode::Auto;
    let mut cwd: Option<PathBuf> = None;
    let mut parser = lexopt::Parser::from_args(args);

    while let Some(arg) = parser.next().map_err(|e| usage_err(e.to_string()))? {
        match arg {
            Short('h') | Long("help") => {
                println!(
                    "Usage: velm context [options]\n       velm-context [options]\n\n\
Options:\n  --cwd PATH               Resolve context for PATH instead of the current directory.\n  \
--format human|plain|json\n  --color auto|always|never\n  -h, --help               Show this help."
                );
                return Ok(ExitCode::SUCCESS);
            }
            Long("format") => {
                let val = parser
                    .value()
                    .map_err(|_| usage_err("Missing value for --format"))?;
                format = ContextFormat::parse(&val.to_string_lossy()).map_err(usage_err)?;
            }
            Long("color") => {
                let val = parser
                    .value()
                    .map_err(|_| usage_err("Missing value for --color"))?;
                color = ColorMode::parse(&val.to_string_lossy()).map_err(usage_err)?;
            }
            Long("cwd") => {
                let val = parser
                    .value()
                    .map_err(|_| usage_err("Missing value for --cwd"))?;
                cwd = Some(PathBuf::from(val));
            }
            Long("prompt-record") => format = ContextFormat::PromptRecord,
            other => return Err(usage_err(format!("Unknown option: {}", other.unexpected()))),
        }
    }

    let target_cwd = match cwd {
        Some(p) => p,
        None => env::current_dir().map_err(|e| usage_err(format!("Cannot read cwd: {e}")))?,
    };
    let paths = VelmPaths::resolve().unwrap_or_else(|_| VelmPaths {
        home: PathBuf::new(),
        config_root: PathBuf::new(),
        cache_root: PathBuf::new(),
        data_root: PathBuf::new(),
        state_root: PathBuf::new(),
    });
    let report = resolve_context(&target_cwd, format == ContextFormat::PromptRecord)
        .map_err(usage_err)?;
    let mut stdout = io::stdout().lock();
    render_context(&report, format, color, &paths, &mut stdout).map_err(|e| (1, e.to_string()))?;
    Ok(ExitCode::SUCCESS)
}

fn cmd_theme(args: Vec<String>) -> CmdResult {
    let mut format = OutputFormat::Human;
    let mut color = ColorMode::Auto;
    let mut quiet = false;
    let mut positionals: Vec<String> = Vec::new();
    let mut parser = lexopt::Parser::from_args(args);

    while let Some(arg) = parser.next().map_err(|e| usage_err(e.to_string()))? {
        match arg {
            Short('h') | Long("help") => {
                println!(
                    "Usage: velm theme [status|list|set <name>|<name>|pick|auto|check [name|path]] [options]\n\
       velm-theme [status|list|set <name>|<name>|auto|check [name|path]] [options]\n\n\
Actions:\n  status                   Show the active theme and palette summary.\n  \
list                     List all installed and user-local themes.\n  \
<name>, set <name>       Apply a theme across managed terminal surfaces.\n  \
pick                     Open the interactive live Theme Studio.\n  \
auto                     Match the current OS light/dark appearance.\n  \
check [name|path]        Audit themes for WCAG contrast, OKLCH hue separation, and ANSI poles.\n\n\
Options:\n  --format human|plain|json\n  --color auto|always|never\n  \
--quiet                  Print no result output.\n  -h, --help               Show this help."
                );
                return Ok(ExitCode::SUCCESS);
            }
            Long("quiet") => quiet = true,
            Long("format") => {
                let val = parser
                    .value()
                    .map_err(|_| usage_err("Missing value for --format."))?;
                format = OutputFormat::parse(&val.to_string_lossy()).map_err(usage_err)?;
            }
            Long("color") => {
                let val = parser
                    .value()
                    .map_err(|_| usage_err("Missing value for --color."))?;
                color = ColorMode::parse(&val.to_string_lossy()).map_err(usage_err)?;
            }
            Value(v) => positionals.push(v.to_string_lossy().into_owned()),
            other => return Err(usage_err(format!("Unknown option: {}", other.unexpected()))),
        }
    }

    let paths = VelmPaths::resolve().map_err(|e| usage_err(e.to_string()))?;

    match positionals.first().map(String::as_str) {
        None | Some("status") => {
            if positionals.len() > 1 {
                return Err(usage_err(format!("Unexpected argument: {}", positionals[1])));
            }
            if !quiet {
                render_theme_status(&paths, format, color, &mut io::stdout().lock())
                    .map_err(|e| (1, e.to_string()))?;
            }
            Ok(ExitCode::SUCCESS)
        }
        Some("list") => {
            if positionals.len() > 1 {
                return Err(usage_err(format!("Unexpected argument: {}", positionals[1])));
            }
            if !quiet {
                render_list(&paths, format, color, &mut io::stdout().lock())
                    .map_err(|e| (1, e.to_string()))?;
            }
            Ok(ExitCode::SUCCESS)
        }
        Some("pick") => {
            if positionals.len() > 1 {
                return Err(usage_err(format!("Unexpected argument: {}", positionals[1])));
            }
            return run_ui_tab(UiTab::Themes, None);
        }
        Some("auto") => {
            if positionals.len() > 1 {
                return Err(usage_err(format!("Unexpected argument: {}", positionals[1])));
            }
            let (target, _os_appearance) = resolve_auto_theme_name(&paths);
            let emit_osc = !quiet && format == OutputFormat::Human;
            let res = apply_theme(&paths, &target, emit_osc).map_err(usage_err)?;
            if !quiet {
                render_applied(&res, format, color, &paths, &mut io::stdout().lock())
                    .map_err(|e| (1, e.to_string()))?;
            }
            Ok(ExitCode::SUCCESS)
        }
        Some("check") => {
            if positionals.len() > 2 {
                return Err(usage_err(format!("Unexpected argument: {}", positionals[2])));
            }
            let mut audits = Vec::new();
            if let Some(target) = positionals.get(1) {
                let target_path = PathBuf::from(target);
                let manifest = if target_path.is_file() {
                    load_manifest(&target_path).map_err(usage_err)?
                } else {
                    if !theme::is_valid_theme_name(target) {
                        return Err(usage_err(format!("Invalid theme name: {target}")));
                    }
                    let Some((f, _)) = resolve_theme_file(&paths, target) else {
                        return Err(usage_err(format!("Unknown theme: {target}")));
                    };
                    load_manifest(&f).map_err(usage_err)?
                };
                audits.push(audit_theme(&manifest));
            } else {
                for entry in list_catalog(&paths) {
                    let m = load_manifest(&entry.path).map_err(usage_err)?;
                    audits.push(audit_theme(&m));
                }
            }
            let failed = audits.iter().any(|a| !a.ok);
            if !quiet {
                render_audits(&audits, format, color, &paths, &mut io::stdout().lock())
                    .map_err(|e| (1, e.to_string()))?;
            }
            if failed {
                Ok(ExitCode::from(1))
            } else {
                Ok(ExitCode::SUCCESS)
            }
        }
        Some("set") => {
            let Some(target) = positionals.get(1) else {
                return Err(usage_err("Missing theme name for set."));
            };
            if positionals.len() > 2 {
                return Err(usage_err(format!("Unexpected argument: {}", positionals[2])));
            }
            let emit_osc = !quiet && format == OutputFormat::Human;
            let res = apply_theme(&paths, target, emit_osc).map_err(usage_err)?;
            if !quiet {
                render_applied(&res, format, color, &paths, &mut io::stdout().lock())
                    .map_err(|e| (1, e.to_string()))?;
            }
            Ok(ExitCode::SUCCESS)
        }
        Some(target) => {
            if positionals.len() > 1 {
                return Err(usage_err(format!("Unexpected argument: {}", positionals[1])));
            }
            let emit_osc = !quiet && format == OutputFormat::Human;
            let res = apply_theme(&paths, target, emit_osc).map_err(usage_err)?;
            if !quiet {
                render_applied(&res, format, color, &paths, &mut io::stdout().lock())
                    .map_err(|e| (1, e.to_string()))?;
            }
            Ok(ExitCode::SUCCESS)
        }
    }
}

fn cmd_wt(args: Vec<String>) -> CmdResult {
    let mut parser = lexopt::Parser::from_args(args);
    let mut sub: Option<String> = None;
    let mut guid: Option<String> = None;
    let mut settings: Option<PathBuf> = None;

    while let Some(arg) = parser.next().map_err(|e| usage_err(e.to_string()))? {
        match arg {
            Short('h') | Long("help") => {
                println!(
                    "Usage: velm wt set-default <guid> --settings <path>\n\n\
Patches Windows Terminal settings.json while preserving JSONC comments."
                );
                return Ok(ExitCode::SUCCESS);
            }
            Long("settings") => {
                let val = parser
                    .value()
                    .map_err(|_| usage_err("Missing value for --settings."))?;
                settings = Some(PathBuf::from(val));
            }
            Value(v) => {
                let s = v.to_string_lossy().into_owned();
                if sub.is_none() {
                    sub = Some(s);
                } else if guid.is_none() {
                    guid = Some(s);
                } else {
                    return Err(usage_err(format!("Unexpected argument: {s}")));
                }
            }
            other => return Err(usage_err(format!("Unknown option: {}", other.unexpected()))),
        }
    }

    if sub.as_deref() != Some("set-default") {
        return Err(usage_err(
            "Usage: velm wt set-default <guid> --settings <path>",
        ));
    }
    let guid = guid.ok_or_else(|| usage_err("Missing profile GUID."))?;
    let settings = settings.ok_or_else(|| usage_err("Missing --settings path."))?;
    let raw = fs::read_to_string(&settings)
        .map_err(|e| usage_err(format!("Could not read {}: {e}", settings.display())))?;
    let patched = jsonc::set_default_profile(&raw, &guid).map_err(usage_err)?;
    atomic_write(&settings, &patched).map_err(|e| (1, e.to_string()))?;
    Ok(ExitCode::SUCCESS)
}

fn cmd_version(args: Vec<String>) -> CmdResult {
    let opts = parse_standard_opts(args)?;
    if opts.help {
        println!(
            "Usage: velm version [options]\n\nOptions:\n  --format human|plain|json\n  \
--color auto|always|never\n  --quiet                 Print no result output.\n  \
-h, --help              Show this help."
        );
        return Ok(ExitCode::SUCCESS);
    }
    if opts.quiet {
        return Ok(ExitCode::SUCCESS);
    }
    let paths = VelmPaths::resolve().map_err(|e| usage_err(e.to_string()))?;
    let report = collect_version(&paths);
    let mut stdout = io::stdout().lock();
    render_version(&report, opts.format, opts.color, &paths, &mut stdout)
        .map_err(|e| (1, e.to_string()))?;
    Ok(ExitCode::SUCCESS)
}

fn cmd_keys(args: Vec<String>) -> CmdResult {
    let opts = parse_standard_opts(args)?;
    if opts.help {
        println!(
            "Usage: velm keys [options]\n\nOptions:\n  --format human|plain|json\n  \
--color auto|always|never\n  --quiet                 Print no result output.\n  \
-h, --help              Show this help."
        );
        return Ok(ExitCode::SUCCESS);
    }
    if opts.quiet {
        return Ok(ExitCode::SUCCESS);
    }
    let paths = VelmPaths::resolve().map_err(|e| usage_err(e.to_string()))?;
    let entries = collect_keys();
    let mut stdout = io::stdout().lock();
    render_keys(&entries, opts.format, opts.color, &paths, &mut stdout)
        .map_err(|e| (1, e.to_string()))?;
    Ok(ExitCode::SUCCESS)
}

fn cmd_status(args: Vec<String>) -> CmdResult {
    let mut format = OutputFormat::Human;
    let mut color = ColorMode::Auto;
    let mut quiet = false;
    let mut cwd: Option<PathBuf> = None;
    let mut parser = lexopt::Parser::from_args(args);

    while let Some(arg) = parser.next().map_err(|e| usage_err(e.to_string()))? {
        match arg {
            Short('h') | Long("help") => {
                println!(
                    "Usage: velm status [options]\n\nOptions:\n  --cwd PATH              \
Inspect workspace context for PATH.\n  --format human|plain|json\n  --color auto|always|never\n  \
--quiet                 Print no result output.\n  -h, --help              Show this help."
                );
                return Ok(ExitCode::SUCCESS);
            }
            Long("quiet") => quiet = true,
            Long("format") => {
                let val = parser
                    .value()
                    .map_err(|_| usage_err("Missing value for --format."))?;
                format = OutputFormat::parse(&val.to_string_lossy()).map_err(usage_err)?;
            }
            Long("color") => {
                let val = parser
                    .value()
                    .map_err(|_| usage_err("Missing value for --color."))?;
                color = ColorMode::parse(&val.to_string_lossy()).map_err(usage_err)?;
            }
            Long("cwd") => {
                let val = parser
                    .value()
                    .map_err(|_| usage_err("Missing value for --cwd."))?;
                cwd = Some(PathBuf::from(val));
            }
            other => return Err(usage_err(format!("Unknown option: {}", other.unexpected()))),
        }
    }

    if quiet {
        return Ok(ExitCode::SUCCESS);
    }
    let paths = VelmPaths::resolve().map_err(|e| usage_err(e.to_string()))?;
    let target_cwd = match cwd {
        Some(p) => p,
        None => env::current_dir().map_err(|e| usage_err(format!("Cannot read cwd: {e}")))?,
    };
    let report = collect_status(&paths, &target_cwd);
    let mut stdout = io::stdout().lock();
    render_status(&report, format, color, &paths, &mut stdout).map_err(|e| (1, e.to_string()))?;
    Ok(ExitCode::SUCCESS)
}

fn cmd_ws(args: Vec<String>) -> CmdResult {
    let mut format = OutputFormat::Human;
    let mut color = ColorMode::Auto;
    let mut quiet = false;
    let mut prefer_tmux = false;
    let mut alias_opt: Option<String> = None;
    let mut positionals: Vec<String> = Vec::new();
    let mut parser = lexopt::Parser::from_args(args);

    while let Some(arg) = parser.next().map_err(|e| usage_err(e.to_string()))? {
        match arg {
            Short('h') | Long("help") => {
                println!(
                    "Usage: velm ws [list|open <name>|<name>|pin [path]|unpin <name>|trust [path]|untrust [path]] [options]\n\n\
Actions:\n  list                     Discover and list Git workspaces with runtime context badges.\n  \
<name>, open <name>      Switch to a workspace (tmux session, WT layout, or shell cd directive).\n  \
pin [path]               Pin a directory to ~/.config/velm/workspaces.toml.\n  \
unpin <name>             Remove a pinned workspace alias.\n  \
trust [path]             Record SHA-256 trust for a repo's .velm.toml layout.\n  \
untrust [path]           Revoke trust for a repo's .velm.toml layout.\n\n\
Options:\n  --name ALIAS             Custom alias when pinning a workspace.\n  \
--tmux                   Prefer creating/attaching a tmux session on Unix.\n  \
--format human|plain|json\n  --color auto|always|never\n  \
--quiet                  Print no result output.\n  -h, --help               Show this help."
                );
                return Ok(ExitCode::SUCCESS);
            }
            Long("quiet") => quiet = true,
            Long("tmux") => prefer_tmux = true,
            Long("name") => {
                let val = parser
                    .value()
                    .map_err(|_| usage_err("Missing value for --name."))?;
                alias_opt = Some(val.to_string_lossy().into_owned());
            }
            Long("format") => {
                let val = parser
                    .value()
                    .map_err(|_| usage_err("Missing value for --format."))?;
                format = OutputFormat::parse(&val.to_string_lossy()).map_err(usage_err)?;
            }
            Long("color") => {
                let val = parser
                    .value()
                    .map_err(|_| usage_err("Missing value for --color."))?;
                color = ColorMode::parse(&val.to_string_lossy()).map_err(usage_err)?;
            }
            Value(v) => positionals.push(v.to_string_lossy().into_owned()),
            other => return Err(usage_err(format!("Unknown option: {}", other.unexpected()))),
        }
    }

    let paths = VelmPaths::resolve().map_err(|e| usage_err(e.to_string()))?;
    let mut stdout = io::stdout().lock();

    match positionals.first().map(String::as_str) {
        None | Some("list") => {
            let report = discover_workspaces(&paths);
            if !quiet {
                render_workspace_list(&report, format, color, &paths, &mut stdout)
                    .map_err(|e| (1, e.to_string()))?;
            }
            Ok(ExitCode::SUCCESS)
        }
        Some("pin") => {
            let target = match positionals.get(1) {
                Some(p) => PathBuf::from(p),
                None => env::current_dir().map_err(|e| usage_err(e.to_string()))?,
            };
            let pinned = pin_workspace(&paths, &target, alias_opt.as_deref()).map_err(usage_err)?;
            if !quiet {
                let r = velm_core::ui::Renderer::new(format, color, &paths);
                match format {
                    OutputFormat::Json => {
                        let _ = writeln!(
                            stdout,
                            "{{\"command\":\"ws\",\"action\":\"pin\",\"name\":\"{}\",\"path\":\"{}\"}}",
                            pinned.name.replace('"', "\\\""),
                            pinned.path.replace('\\', "\\\\").replace('"', "\\\"")
                        );
                    }
                    OutputFormat::Plain => {
                        let _ = writeln!(stdout, "workspace\tpinned\t{}\t{}", pinned.name, pinned.path);
                    }
                    OutputFormat::Human => {
                        let _ = r.title(&mut stdout, "workspaces");
                        let _ = r.row(&mut stdout, &pinned.name, &pinned.path, velm_core::ui::Tone::Accent);
                        let _ = r.outcome(&mut stdout, velm_core::ui::Tone::Success, "Workspace pinned");
                    }
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        Some("unpin") => {
            let Some(name) = positionals.get(1) else {
                return Err(usage_err("Missing workspace alias for unpin."));
            };
            let removed = unpin_workspace(&paths, name).map_err(usage_err)?;
            if !removed {
                return Err(usage_err(format!("Pinned workspace not found: {name}")));
            }
            if !quiet {
                let r = velm_core::ui::Renderer::new(format, color, &paths);
                match format {
                    OutputFormat::Json => {
                        let _ = writeln!(
                            stdout,
                            "{{\"command\":\"ws\",\"action\":\"unpin\",\"name\":\"{}\"}}",
                            name.replace('"', "\\\"")
                        );
                    }
                    OutputFormat::Plain => {
                        let _ = writeln!(stdout, "workspace\tunpinned\t{name}");
                    }
                    OutputFormat::Human => {
                        let _ = r.outcome(&mut stdout, velm_core::ui::Tone::Success, &format!("Unpinned · {name}"));
                    }
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        Some("trust") => {
            let target = match positionals.get(1) {
                Some(p) => PathBuf::from(p),
                None => env::current_dir().map_err(|e| usage_err(e.to_string()))?,
            };
            let (dir_str, hash) = trust_workspace(&paths, &target).map_err(usage_err)?;
            if !quiet {
                let r = velm_core::ui::Renderer::new(format, color, &paths);
                let short: String = hash.chars().take(12).collect();
                match format {
                    OutputFormat::Json => {
                        let _ = writeln!(
                            stdout,
                            "{{\"command\":\"ws\",\"action\":\"trust\",\"path\":\"{}\",\"sha256\":\"{hash}\"}}",
                            dir_str.replace('\\', "\\\\").replace('"', "\\\"")
                        );
                    }
                    OutputFormat::Plain => {
                        let _ = writeln!(stdout, "workspace\ttrusted\t{dir_str}\t{hash}");
                    }
                    OutputFormat::Human => {
                        let _ = r.title(&mut stdout, "workspaces");
                        let _ = r.row(&mut stdout, "Trusted", &dir_str, velm_core::ui::Tone::Accent);
                        let _ = r.row(&mut stdout, "Manifest", &format!("sha256:{short}"), velm_core::ui::Tone::Muted);
                        let _ = r.outcome(&mut stdout, velm_core::ui::Tone::Success, "Workspace layout trusted");
                    }
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        Some("untrust") => {
            let target = match positionals.get(1) {
                Some(p) => PathBuf::from(p),
                None => env::current_dir().map_err(|e| usage_err(e.to_string()))?,
            };
            let removed = untrust_workspace(&paths, &target).map_err(usage_err)?;
            if !quiet {
                let r = velm_core::ui::Renderer::new(format, color, &paths);
                match format {
                    OutputFormat::Json => {
                        let _ = writeln!(
                            stdout,
                            "{{\"command\":\"ws\",\"action\":\"untrust\",\"removed\":{removed}}}"
                        );
                    }
                    OutputFormat::Plain => {
                        let _ = writeln!(stdout, "workspace\tuntrusted\t{}", u8::from(removed));
                    }
                    OutputFormat::Human => {
                        let msg = if removed {
                            "Workspace trust revoked"
                        } else {
                            "Workspace was not trusted"
                        };
                        let _ = r.outcome(&mut stdout, velm_core::ui::Tone::Text, msg);
                    }
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        Some("open") => {
            let Some(target) = positionals.get(1) else {
                return Err(usage_err("Missing workspace name or path for open."));
            };
            let report = open_workspace(&paths, target, prefer_tmux).map_err(usage_err)?;
            if !quiet {
                render_workspace_open(&report, format, color, &paths, &mut stdout)
                    .map_err(|e| (1, e.to_string()))?;
            }
            Ok(ExitCode::SUCCESS)
        }
        Some(target) => {
            let report = open_workspace(&paths, target, prefer_tmux).map_err(usage_err)?;
            if !quiet {
                render_workspace_open(&report, format, color, &paths, &mut stdout)
                    .map_err(|e| (1, e.to_string()))?;
            }
            Ok(ExitCode::SUCCESS)
        }
    }
}

fn cmd_ssh(args: Vec<String>) -> CmdResult {
    let mut pre_args: Vec<String> = Vec::new();
    let mut extra_args: Vec<String> = Vec::new();
    let mut seen_sep = false;
    for a in args {
        if !seen_sep && a == "--" {
            seen_sep = true;
            continue;
        }
        if seen_sep {
            extra_args.push(a);
        } else {
            pre_args.push(a);
        }
    }

    let mut format = OutputFormat::Human;
    let mut color = ColorMode::Auto;
    let mut quiet = false;
    let mut bootstrap = false;
    let mut dry_run = false;
    let mut tag: Option<String> = None;
    let mut positionals: Vec<String> = Vec::new();
    let mut parser = lexopt::Parser::from_args(pre_args);

    while let Some(arg) = parser.next().map_err(|e| usage_err(e.to_string()))? {
        match arg {
            Short('h') | Long("help") => {
                println!(
                    "Usage: velm ssh [list|connect <host>|<host>|sync <host>] [options] [-- <ssh args...>]\n\n\
Actions:\n  list                     List hosts parsed from ~/.ssh/config with environment roles.\n  \
<host>, connect <host>   Connect with tab title and prod/staging OSC guardrails.\n  \
sync <host>              Sync active theme and safe non-secret preferences to a remote host.\n\n\
Options:\n  --bootstrap              Bootstrap velm server profile on remote host if missing.\n  \
--tag TAG                Pin release tag when bootstrapping.\n  \
--dry-run                Preview remote sync plan without connecting.\n  \
--format human|plain|json\n  --color auto|always|never\n  \
--quiet                  Print no result output.\n  -h, --help               Show this help."
                );
                return Ok(ExitCode::SUCCESS);
            }
            Long("quiet") => quiet = true,
            Long("bootstrap") => bootstrap = true,
            Long("dry-run") => dry_run = true,
            Long("tag") => {
                let val = parser
                    .value()
                    .map_err(|_| usage_err("Missing value for --tag."))?;
                tag = Some(val.to_string_lossy().into_owned());
            }
            Long("format") => {
                let val = parser
                    .value()
                    .map_err(|_| usage_err("Missing value for --format."))?;
                format = OutputFormat::parse(&val.to_string_lossy()).map_err(usage_err)?;
            }
            Long("color") => {
                let val = parser
                    .value()
                    .map_err(|_| usage_err("Missing value for --color."))?;
                color = ColorMode::parse(&val.to_string_lossy()).map_err(usage_err)?;
            }
            Value(v) => positionals.push(v.to_string_lossy().into_owned()),
            other => return Err(usage_err(format!("Unknown option: {}", other.unexpected()))),
        }
    }

    let paths = VelmPaths::resolve().map_err(|e| usage_err(e.to_string()))?;

    match positionals.first().map(String::as_str) {
        None | Some("list") => {
            let report = discover_hosts(&paths);
            if !quiet {
                let mut stdout = io::stdout().lock();
                render_ssh_list(&report, format, color, &paths, &mut stdout)
                    .map_err(|e| (1, e.to_string()))?;
            }
            Ok(ExitCode::SUCCESS)
        }
        Some("sync") => {
            let Some(host) = positionals.get(1) else {
                return Err(usage_err("Missing host for `velm ssh sync <host>`."));
            };
            let report = sync_remote(&paths, host, bootstrap, tag.as_deref(), dry_run, quiet)
                .map_err(|e| (1, e))?;
            if !quiet {
                let mut stdout = io::stdout().lock();
                render_ssh_sync(&report, format, color, &paths, &mut stdout)
                    .map_err(|e| (1, e.to_string()))?;
            }
            Ok(ExitCode::SUCCESS)
        }
        Some("connect") => {
            let Some(host) = positionals.get(1) else {
                return Err(usage_err("Missing host for `velm ssh connect <host>`."));
            };
            let code = connect_ssh(&paths, host, &extra_args).map_err(|e| (1, e))?;
            Ok(ExitCode::from(code as u8))
        }
        Some(host) => {
            let code = connect_ssh(&paths, host, &extra_args).map_err(|e| (1, e))?;
            Ok(ExitCode::from(code as u8))
        }
    }
}

fn cmd_ui(args: Vec<String>) -> CmdResult {
    let mut initial_tab = UiTab::Workspaces;
    let mut cwd: Option<PathBuf> = None;
    let mut tab_set = false;
    let mut parser = lexopt::Parser::from_args(args);

    while let Some(arg) = parser.next().map_err(|e| usage_err(e.to_string()))? {
        match arg {
            Short('h') | Long("help") => {
                println!(
                    "Usage: velm ui [workspaces|tasks|ssh|themes|system] [options]\n\n\
Opens the keyboard-first velm workbench palette & live Theme Studio (bound to Alt+V).\n\n\
Options:\n  --cwd PATH              Inspect workspace/tasks from PATH.\n  \
-h, --help              Show this help."
                );
                return Ok(ExitCode::SUCCESS);
            }
            Long("cwd") => {
                let val = parser
                    .value()
                    .map_err(|_| usage_err("Missing value for --cwd."))?;
                cwd = Some(PathBuf::from(val));
            }
            Value(v) => {
                let s = v.to_string_lossy().into_owned();
                if tab_set {
                    return Err(usage_err(format!("Unexpected argument: {s}")));
                }
                initial_tab = UiTab::parse(&s).map_err(usage_err)?;
                tab_set = true;
            }
            other => return Err(usage_err(format!("Unknown option: {}", other.unexpected()))),
        }
    }

    run_ui_tab(initial_tab, cwd)
}

fn run_ui_tab(initial_tab: UiTab, cwd: Option<PathBuf>) -> CmdResult {
    let paths = VelmPaths::resolve().map_err(|e| usage_err(e.to_string()))?;
    let target_cwd = match cwd {
        Some(p) => p,
        None => env::current_dir().map_err(|e| usage_err(format!("Cannot read cwd: {e}")))?,
    };
    let action = run_ui(&paths, &target_cwd, initial_tab).map_err(usage_err)?;
    match action {
        UiAction::None => Ok(ExitCode::SUCCESS),
        UiAction::ThemeApplied { name } => {
            println!("Theme set · {name}");
            Ok(ExitCode::SUCCESS)
        }
        UiAction::OpenWorkspace { path } => {
            let report = open_workspace(&paths, &path, false).map_err(usage_err)?;
            let mut stdout = io::stdout().lock();
            render_workspace_open(&report, OutputFormat::Human, ColorMode::Auto, &paths, &mut stdout)
                .map_err(|e| (1, e.to_string()))?;
            Ok(ExitCode::SUCCESS)
        }
        UiAction::RunTask(task) => {
            let code = execute_task(&task, &[], false).map_err(|e| (1, e))?;
            Ok(ExitCode::from(code as u8))
        }
        UiAction::ConnectSsh { host } => {
            let code = connect_ssh(&paths, &host, &[]).map_err(|e| (1, e))?;
            Ok(ExitCode::from(code as u8))
        }
    }
}
