use std::env;
use std::io;
use std::path::PathBuf;
use std::process::ExitCode;

use lexopt::prelude::*;

use velm_core::context::{render_context, resolve_context, ContextFormat};
use velm_core::keys::{collect_keys, render_keys};
use velm_core::paths::VelmPaths;
use velm_core::status::{collect_status, render_status};
use velm_core::ui::{ColorMode, OutputFormat};
use velm_core::version::{collect_version, format_compact, render_version};

const ROOT_HELP: &str = "\
velm

Usage
  velm <command> [options]

Commands
  status      Show workbench overview, theme, and active workspace
  context     Explain project context and toolchains
  keys        Show environment-aware daily keybindings
  version     Show installed release and source identity

Run `velm <command> --help` for details.";

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(err) => {
            eprintln!("{err}");
            ExitCode::from(2)
        }
    }
}

fn run() -> Result<ExitCode, String> {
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
            let paths = VelmPaths::resolve().map_err(|e| e.to_string())?;
            println!("{}", format_compact(&paths));
            Ok(ExitCode::SUCCESS)
        }
        "context" => cmd_context(raw_args),
        "version" => cmd_version(raw_args),
        "keys" => cmd_keys(raw_args),
        "status" => cmd_status(raw_args),
        other => Err(format!(
            "Unknown command: {other}\nRun 'velm --help' for usage."
        )),
    }
}

struct StandardOpts {
    format: OutputFormat,
    color: ColorMode,
    quiet: bool,
    help: bool,
}

fn parse_standard_opts(args: Vec<String>) -> Result<StandardOpts, String> {
    let mut format = OutputFormat::Human;
    let mut color = ColorMode::Auto;
    let mut quiet = false;
    let mut parser = lexopt::Parser::from_args(args);

    while let Some(arg) = parser.next().map_err(|e| e.to_string())? {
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
                    .map_err(|_| "Missing value for --format.".to_string())?;
                format = OutputFormat::parse(&val.to_string_lossy())?;
            }
            Long("color") => {
                let val = parser
                    .value()
                    .map_err(|_| "Missing value for --color.".to_string())?;
                color = ColorMode::parse(&val.to_string_lossy())?;
            }
            other => return Err(format!("Unknown option: {}", other.unexpected())),
        }
    }

    Ok(StandardOpts {
        format,
        color,
        quiet,
        help: false,
    })
}

fn cmd_context(args: Vec<String>) -> Result<ExitCode, String> {
    let mut format = ContextFormat::Human;
    let mut color = ColorMode::Auto;
    let mut cwd: Option<PathBuf> = None;
    let mut parser = lexopt::Parser::from_args(args);

    while let Some(arg) = parser.next().map_err(|e| e.to_string())? {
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
                    .map_err(|_| "Missing value for --format".to_string())?;
                format = ContextFormat::parse(&val.to_string_lossy())?;
            }
            Long("color") => {
                let val = parser
                    .value()
                    .map_err(|_| "Missing value for --color".to_string())?;
                color = ColorMode::parse(&val.to_string_lossy())?;
            }
            Long("cwd") => {
                let val = parser
                    .value()
                    .map_err(|_| "Missing value for --cwd".to_string())?;
                cwd = Some(PathBuf::from(val));
            }
            Long("prompt-record") => format = ContextFormat::PromptRecord,
            other => return Err(format!("Unknown option: {}", other.unexpected())),
        }
    }

    let target_cwd = match cwd {
        Some(p) => p,
        None => env::current_dir().map_err(|e| format!("Cannot read current directory: {e}"))?,
    };
    let paths = VelmPaths::resolve().unwrap_or_else(|_| VelmPaths {
        home: PathBuf::new(),
        config_root: PathBuf::new(),
        cache_root: PathBuf::new(),
        data_root: PathBuf::new(),
        state_root: PathBuf::new(),
    });
    let report = resolve_context(&target_cwd, format == ContextFormat::PromptRecord)?;
    let mut stdout = io::stdout().lock();
    render_context(&report, format, color, &paths, &mut stdout).map_err(|e| e.to_string())?;
    Ok(ExitCode::SUCCESS)
}

fn cmd_version(args: Vec<String>) -> Result<ExitCode, String> {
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
    let paths = VelmPaths::resolve().map_err(|e| e.to_string())?;
    let report = collect_version(&paths);
    let mut stdout = io::stdout().lock();
    render_version(&report, opts.format, opts.color, &paths, &mut stdout)
        .map_err(|e| e.to_string())?;
    Ok(ExitCode::SUCCESS)
}

fn cmd_keys(args: Vec<String>) -> Result<ExitCode, String> {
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
    let paths = VelmPaths::resolve().map_err(|e| e.to_string())?;
    let entries = collect_keys();
    let mut stdout = io::stdout().lock();
    render_keys(&entries, opts.format, opts.color, &paths, &mut stdout)
        .map_err(|e| e.to_string())?;
    Ok(ExitCode::SUCCESS)
}

fn cmd_status(args: Vec<String>) -> Result<ExitCode, String> {
    let mut format = OutputFormat::Human;
    let mut color = ColorMode::Auto;
    let mut quiet = false;
    let mut cwd: Option<PathBuf> = None;
    let mut parser = lexopt::Parser::from_args(args);

    while let Some(arg) = parser.next().map_err(|e| e.to_string())? {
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
                    .map_err(|_| "Missing value for --format.".to_string())?;
                format = OutputFormat::parse(&val.to_string_lossy())?;
            }
            Long("color") => {
                let val = parser
                    .value()
                    .map_err(|_| "Missing value for --color.".to_string())?;
                color = ColorMode::parse(&val.to_string_lossy())?;
            }
            Long("cwd") => {
                let val = parser
                    .value()
                    .map_err(|_| "Missing value for --cwd.".to_string())?;
                cwd = Some(PathBuf::from(val));
            }
            other => return Err(format!("Unknown option: {}", other.unexpected())),
        }
    }

    if quiet {
        return Ok(ExitCode::SUCCESS);
    }
    let paths = VelmPaths::resolve().map_err(|e| e.to_string())?;
    let target_cwd = match cwd {
        Some(p) => p,
        None => env::current_dir().map_err(|e| format!("Cannot read current directory: {e}"))?,
    };
    let report = collect_status(&paths, &target_cwd);
    let mut stdout = io::stdout().lock();
    render_status(&report, format, color, &paths, &mut stdout).map_err(|e| e.to_string())?;
    Ok(ExitCode::SUCCESS)
}
