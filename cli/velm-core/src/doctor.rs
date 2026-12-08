use std::env;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;

use serde::Serialize;

use crate::paths::{find_on_path, read_trimmed_file, VelmPaths};
use crate::ui::{clean_text, ColorMode, OutputFormat, Renderer, Tone};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckStatus {
    Pass,
    Warn,
    Fail,
}

impl CheckStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pass => "pass",
            Self::Warn => "warn",
            Self::Fail => "fail",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct CheckItem {
    pub id: String,
    pub status: &'static str,
    pub section: String,
    pub label: String,
    pub value: String,
    pub detail: String,
    #[serde(skip_serializing)]
    pub inventory: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct DoctorSummary {
    pub checks: usize,
    pub pass: usize,
    pub warning: usize,
    pub failure: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct DoctorReport {
    pub command: &'static str,
    pub profile: String,
    pub quick: bool,
    pub summary: DoctorSummary,
    pub checks: Vec<CheckItem>,
}

pub fn extract_semver_token(line: &str) -> String {
    let bytes = line.as_bytes();
    let n = bytes.len();
    let mut i = 0;
    while i < n {
        let start = i;
        if (bytes[i] == b'v' || bytes[i] == b'V')
            && i + 1 < n
            && bytes[i + 1].is_ascii_digit()
        {
            i += 1;
        }
        if i < n && bytes[i].is_ascii_digit() {
            let mut dots = 0usize;
            while i < n && bytes[i].is_ascii_digit() {
                i += 1;
            }
            while i + 1 < n && bytes[i] == b'.' && bytes[i + 1].is_ascii_digit() {
                dots += 1;
                i += 1;
                while i < n && bytes[i].is_ascii_digit() {
                    i += 1;
                }
            }
            if dots >= 1 {
                while i < n
                    && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'.' || bytes[i] == b'-')
                {
                    if (bytes[i] == b'.' || bytes[i] == b'-')
                        && (i + 1 >= n || !bytes[i + 1].is_ascii_alphanumeric())
                    {
                        break;
                    }
                    i += 1;
                }
                return line[start..i].to_string();
            }
        }
        i = start + 1;
    }
    clean_text(line.trim())
}

pub fn probe_tool_version(bin: &Path) -> String {
    let Ok(out) = Command::new(bin).arg("--version").output() else {
        return String::new();
    };
    let stdout = String::from_utf8_lossy(&out.stdout);
    let first = stdout.lines().next().unwrap_or("");
    let tok = extract_semver_token(first);
    if !tok.is_empty() {
        return tok;
    }
    let stderr = String::from_utf8_lossy(&out.stderr);
    extract_semver_token(stderr.lines().next().unwrap_or(""))
}

fn dir_size_bytes(path: &Path) -> u64 {
    if !path.exists() {
        return 0;
    }
    if path.is_file() {
        return fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    }
    let Ok(rd) = fs::read_dir(path) else {
        return 0;
    };
    let mut total = 0u64;
    for entry in rd.flatten() {
        let p = entry.path();
        if let Ok(ft) = entry.file_type() {
            if ft.is_file() {
                total = total.saturating_add(entry.metadata().map(|m| m.len()).unwrap_or(0));
            } else if ft.is_dir() {
                total = total.saturating_add(dir_size_bytes(&p));
            }
        }
    }
    total
}

fn human_bytes(n: u64) -> String {
    if n >= 1_073_741_824 {
        format!("{:.1} GiB", (n as f64) / 1_073_741_824.0)
    } else if n >= 1_048_576 {
        format!("{:.1} MiB", (n as f64) / 1_048_576.0)
    } else if n >= 1_024 {
        format!("{:.1} KiB", (n as f64) / 1_024.0)
    } else {
        format!("{n} B")
    }
}

fn count_prefixed(dir: &Path, prefix: &str, dirs_only: bool) -> usize {
    let Ok(rd) = fs::read_dir(dir) else {
        return 0;
    };
    rd.flatten()
        .filter(|e| {
            let ok_name = e
                .file_name()
                .to_str()
                .is_some_and(|n| n.starts_with(prefix));
            if !ok_name {
                return false;
            }
            match e.file_type() {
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

fn make_check(
    id: &str,
    status: CheckStatus,
    section: &str,
    label: &str,
    value: &str,
    detail: &str,
    inventory: bool,
) -> CheckItem {
    CheckItem {
        id: clean_text(id),
        status: status.as_str(),
        section: clean_text(section),
        label: clean_text(label),
        value: clean_text(value),
        detail: clean_text(detail),
        inventory,
    }
}

pub fn run_doctor(paths: &VelmPaths, quick: bool) -> DoctorReport {
    let state = paths.velm_state();
    let source = paths.velm_source();
    let profile = read_trimmed_file(&state.join("profile")).unwrap_or_else(|| "unknown".to_string());
    let no_font = read_trimmed_file(&state.join("no-font")).as_deref() == Some("1");
    let no_terminal_config =
        read_trimmed_file(&state.join("no-terminal-config")).as_deref() == Some("1");

    let mut checks: Vec<CheckItem> = Vec::new();

    if state.join("original-backup").is_file() {
        checks.push(make_check(
            "restore_point",
            CheckStatus::Pass,
            "Safety",
            "Restore point",
            "recorded",
            "",
            false,
        ));
    } else {
        checks.push(make_check(
            "restore_point",
            CheckStatus::Warn,
            "Safety",
            "Restore point",
            "missing",
            "original pre-install restore point is not recorded",
            false,
        ));
    }

    let tx_root = state.join("backups").join("transactions");
    let manual_root = state.join("backups").join("manual");
    let tx_count = count_prefixed(&tx_root, "install-", true);
    let manual_count = count_prefixed(&manual_root, "manual-", false);
    checks.push(make_check(
        "transaction_backups",
        CheckStatus::Pass,
        "Safety",
        "Transaction backups",
        &format!("{tx_count} · {}", human_bytes(dir_size_bytes(&tx_root))),
        "",
        false,
    ));
    checks.push(make_check(
        "manual_backups",
        CheckStatus::Pass,
        "Safety",
        "Manual backups",
        &format!("{manual_count} · {}", human_bytes(dir_size_bytes(&manual_root))),
        "never auto-pruned",
        false,
    ));

    #[cfg(not(windows))]
    {
        let font_manifest = state.join("fonts").join("current");
        if let Ok(raw) = fs::read_to_string(&font_manifest) {
            let mut count = 0usize;
            let mut bytes = 0u64;
            for line in raw.lines() {
                let p = line.trim();
                if p.is_empty() {
                    continue;
                }
                count += 1;
                if let Ok(meta) = fs::metadata(p) {
                    if meta.is_file() {
                        bytes = bytes.saturating_add(meta.len());
                    }
                }
            }
            checks.push(make_check(
                "managed_fonts",
                CheckStatus::Pass,
                "Tools",
                "Managed fonts",
                &format!("{count} faces · {}", human_bytes(bytes)),
                "",
                false,
            ));
        }
    }
    #[cfg(windows)]
    {
        if profile != "minimal" && !no_font {
            let font_manifest = state.join("fonts").join("current.json");
            if let Ok(raw) = fs::read_to_string(&font_manifest) {
                match serde_json::from_str::<Vec<serde_json::Value>>(&raw) {
                    Ok(records) => {
                        let mut present = 0usize;
                        let mut bytes = 0u64;
                        for rec in records {
                            if let Some(p) = rec.get("path").and_then(|v| v.as_str()) {
                                if let Ok(meta) = fs::metadata(p) {
                                    if meta.is_file() {
                                        present += 1;
                                        bytes = bytes.saturating_add(meta.len());
                                    }
                                }
                            }
                        }
                        if present == 4 {
                            checks.push(make_check(
                                "managed_fonts",
                                CheckStatus::Pass,
                                "Tools",
                                "Managed fonts",
                                &format!("4 faces · {}", human_bytes(bytes)),
                                "",
                                false,
                            ));
                        } else {
                            checks.push(make_check(
                                "managed_fonts",
                                CheckStatus::Warn,
                                "Tools",
                                "Managed fonts",
                                &format!("{present}/4 faces"),
                                "managed font set is incomplete",
                                false,
                            ));
                        }
                    }
                    Err(_) => checks.push(make_check(
                        "managed_fonts",
                        CheckStatus::Warn,
                        "Tools",
                        "Managed fonts",
                        "invalid",
                        "managed font manifest is invalid",
                        false,
                    )),
                }
            }
        }
        let stale = state.join("fonts").join("stale.txt");
        if let Ok(raw) = fs::read_to_string(&stale) {
            let n = raw.lines().filter(|l| !l.trim().is_empty()).count();
            if n > 0 {
                checks.push(make_check(
                    "stale_fonts",
                    CheckStatus::Warn,
                    "Tools",
                    "Managed fonts",
                    &format!("{n} stale"),
                    "locked managed font files remain; velm deps sync will retry cleanup",
                    false,
                ));
            }
        }
    }
    let _ = (no_font, no_terminal_config);

    #[cfg(not(windows))]
    let tool_specs: Vec<(&str, &str, &str, &str, bool)> = vec![
        ("zsh", "zsh", "Zsh", "Shell", false),
        ("git", "git", "Git", "Shell", false),
        ("oh_my_posh", "oh-my-posh", "Oh My Posh", "Tools", false),
        ("atuin", "atuin", "Atuin", "Tools", false),
        ("fzf", "fzf", "fzf", "Tools", false),
        ("zoxide", "zoxide", "zoxide", "Tools", false),
        ("chezmoi", "chezmoi", "chezmoi", "Tools", false),
    ];
    #[cfg(windows)]
    let tool_specs: Vec<(&str, &str, &str, &str, bool)> = vec![
        ("pwsh", "pwsh", "PowerShell", "Shell", true),
        ("git", "git", "Git", "Shell", false),
        ("oh_my_posh", "oh-my-posh", "Oh My Posh", "Tools", false),
        ("atuin", "atuin", "Atuin", "Tools", false),
        ("fzf", "fzf", "fzf", "Tools", false),
        ("zoxide", "zoxide", "zoxide", "Tools", false),
        ("chezmoi", "chezmoi", "chezmoi", "Tools", false),
    ];

    let theme_path = paths
        .config_root
        .join("oh-my-posh")
        .join("velm.omp.json");
    let is_server = profile == "server";

    let (tool_results, tmux_result, omp_result, atuin_db_result) = thread::scope(|scope| {
        let handles: Vec<_> = tool_specs
            .iter()
            .map(|&(id, cmd, label, section, required)| {
                scope.spawn(move || {
                    if let Some(bin) = find_on_path(cmd) {
                        let ver = probe_tool_version(&bin);
                        make_check(id, CheckStatus::Pass, section, label, &ver, "", true)
                    } else {
                        let status = if required {
                            CheckStatus::Fail
                        } else {
                            CheckStatus::Warn
                        };
                        let detail = format!(
                            "{cmd} is missing; related features will degrade gracefully"
                        );
                        make_check(id, status, section, label, "missing", &detail, true)
                    }
                })
            })
            .collect();

        let h_tmux = scope.spawn(move || {
            if !is_server {
                return None;
            }
            if let Some(bin) = find_on_path("tmux") {
                let ver = Command::new(bin)
                    .arg("-V")
                    .output()
                    .ok()
                    .map(|o| {
                        String::from_utf8_lossy(&o.stdout)
                            .split_whitespace()
                            .nth(1)
                            .unwrap_or("")
                            .to_string()
                    })
                    .unwrap_or_default();
                Some(make_check(
                    "tmux",
                    CheckStatus::Pass,
                    "Tools",
                    "tmux",
                    &ver,
                    "",
                    true,
                ))
            } else {
                Some(make_check(
                    "tmux",
                    CheckStatus::Warn,
                    "Tools",
                    "tmux",
                    "missing",
                    "tmux is missing from the server profile",
                    true,
                ))
            }
        });

        let theme_ref = &theme_path;
        let h_omp = scope.spawn(move || check_omp_theme(theme_ref));

        let h_atuin = scope.spawn(|| {
            let bin = find_on_path("atuin")?;
            let ok = Command::new(bin)
                .args(["search", "--limit", "1", "--cmd-only", ""])
                .output()
                .is_ok_and(|o| o.status.success());
            if ok {
                Some(make_check(
                    "atuin_database",
                    CheckStatus::Pass,
                    "Configuration",
                    "Atuin database",
                    "readable",
                    "",
                    false,
                ))
            } else {
                Some(make_check(
                    "atuin_database",
                    CheckStatus::Warn,
                    "Configuration",
                    "Atuin database",
                    "unreadable",
                    "Atuin history database check failed",
                    false,
                ))
            }
        });

        let results: Vec<CheckItem> = handles
            .into_iter()
            .filter_map(|h| h.join().ok())
            .collect();
        (
            results,
            h_tmux.join().ok().flatten(),
            h_omp.join().ok(),
            h_atuin.join().ok().flatten(),
        )
    });

    checks.extend(tool_results);
    if let Some(c) = tmux_result {
        checks.push(c);
    }
    if let Some(c) = omp_result {
        checks.push(c);
    }

    #[cfg(windows)]
    if profile != "minimal" {
        let opt_specs = [
            ("eza", "eza", "eza"),
            ("bat", "bat", "bat"),
            ("fd", "fd", "fd"),
            ("rg", "rg", "ripgrep"),
            ("delta", "delta", "delta"),
            ("lazygit", "lazygit", "lazygit"),
            ("yazi", "yazi", "yazi"),
        ];
        let opt_results: Vec<CheckItem> = thread::scope(|scope| {
            let handles: Vec<_> = opt_specs
                .iter()
                .map(|&(id, cmd, label)| {
                    scope.spawn(move || {
                        let bin = find_on_path(cmd)?;
                        let ver = probe_tool_version(&bin);
                        Some(make_check(id, CheckStatus::Pass, "Tools", label, &ver, "", true))
                    })
                })
                .collect();
            handles
                .into_iter()
                .filter_map(|h| h.join().ok().flatten())
                .collect()
        });
        checks.extend(opt_results);
    }

    #[cfg(not(windows))]
    {
        let plugin_root = paths.data_root.join("velm").join("zsh-plugins");
        for (id, label, rel) in [
            (
                "zsh_autosuggestions",
                "zsh-autosuggestions",
                "zsh-autosuggestions/zsh-autosuggestions.zsh",
            ),
            ("fzf_tab", "fzf-tab", "fzf-tab/fzf-tab.plugin.zsh"),
            (
                "zsh_syntax_highlighting",
                "syntax-highlighting",
                "zsh-syntax-highlighting/zsh-syntax-highlighting.zsh",
            ),
        ] {
            let p = plugin_root.join(rel);
            if p.is_file() {
                checks.push(make_check(
                    id,
                    CheckStatus::Pass,
                    "Configuration",
                    label,
                    "present",
                    "",
                    false,
                ));
            } else {
                checks.push(make_check(
                    id,
                    CheckStatus::Warn,
                    "Configuration",
                    label,
                    "missing",
                    &format!("plugin is missing: {}", p.display()),
                    false,
                ));
            }
        }
        if plugin_root.join("zsh-completions").join("src").is_dir() {
            checks.push(make_check(
                "zsh_completions",
                CheckStatus::Pass,
                "Configuration",
                "zsh-completions",
                "present",
                "",
                false,
            ));
        } else {
            checks.push(make_check(
                "zsh_completions",
                CheckStatus::Warn,
                "Configuration",
                "zsh-completions",
                "missing",
                "zsh-completions is missing",
                false,
            ));
        }

        if let Some(zsh_bin) = find_on_path("zsh") {
            let zsh_dir = paths.config_root.join("zsh");
            if zsh_dir.is_dir() {
                let mut zsh_files = Vec::new();
                collect_ext_files(&zsh_dir, "zsh", &mut zsh_files);
                let mut bad = false;
                for f in zsh_files {
                    let ok = Command::new(&zsh_bin)
                        .arg("-n")
                        .arg(&f)
                        .output()
                        .is_ok_and(|o| o.status.success());
                    if !ok {
                        checks.push(make_check(
                            "zsh_syntax",
                            CheckStatus::Fail,
                            "Configuration",
                            "Zsh syntax",
                            "invalid",
                            &format!("configuration does not parse: {}", f.display()),
                            false,
                        ));
                        bad = true;
                    }
                }
                if !bad {
                    checks.push(make_check(
                        "zsh_syntax",
                        CheckStatus::Pass,
                        "Configuration",
                        "Zsh syntax",
                        "parses",
                        "",
                        false,
                    ));
                }
            } else {
                checks.push(make_check(
                    "zsh_config",
                    CheckStatus::Warn,
                    "Configuration",
                    "Zsh configuration",
                    "missing",
                    "managed Zsh configuration directory is absent",
                    false,
                ));
            }

            if !quick {
                let insecure = Command::new(&zsh_bin)
                    .args(["-dfc", "autoload -Uz compaudit; compaudit"])
                    .output()
                    .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
                    .unwrap_or_default();
                if insecure.is_empty() {
                    checks.push(make_check(
                        "compaudit",
                        CheckStatus::Pass,
                        "Configuration",
                        "Completion paths",
                        "secure",
                        "",
                        false,
                    ));
                } else {
                    checks.push(make_check(
                        "compaudit",
                        CheckStatus::Warn,
                        "Configuration",
                        "Completion paths",
                        "insecure",
                        &format!("insecure paths: {insecure}"),
                        false,
                    ));
                }
            }
        }
    }

    #[cfg(windows)]
    {
        let managed_prof = paths.velm_config().join("powershell").join("profile.ps1");
        if managed_prof.is_file() {
            checks.push(make_check(
                "managed_profile",
                CheckStatus::Pass,
                "Configuration",
                "PowerShell profile",
                "installed",
                "",
                false,
            ));
        } else {
            checks.push(make_check(
                "managed_profile",
                CheckStatus::Fail,
                "Configuration",
                "PowerShell profile",
                "missing",
                "managed PowerShell profile is missing",
                false,
            ));
        }
        if profile != "minimal" && !no_terminal_config {
            if let Some(lad) = env::var_os("LOCALAPPDATA") {
                let frag = PathBuf::from(lad)
                    .join("Microsoft")
                    .join("Windows Terminal")
                    .join("Fragments")
                    .join("velm")
                    .join("velm.json");
                if frag.is_file() {
                    let valid = fs::read_to_string(&frag)
                        .ok()
                        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
                        .is_some();
                    if valid {
                        checks.push(make_check(
                            "terminal_fragment",
                            CheckStatus::Pass,
                            "Configuration",
                            "Windows Terminal",
                            "parses",
                            "",
                            false,
                        ));
                    } else {
                        checks.push(make_check(
                            "terminal_fragment",
                            CheckStatus::Fail,
                            "Configuration",
                            "Windows Terminal",
                            "invalid",
                            "managed fragment is invalid",
                            false,
                        ));
                    }
                } else {
                    checks.push(make_check(
                        "terminal_fragment",
                        CheckStatus::Warn,
                        "Configuration",
                        "Windows Terminal",
                        "missing",
                        "managed fragment is absent",
                        false,
                    ));
                }
            }
        }
    }

    if let Some(c) = atuin_db_result {
        checks.push(c);
    }

    #[cfg(not(windows))]
    {
        let term = env::var("TERM").unwrap_or_default();
        if term == "dumb" {
            checks.push(make_check(
                "terminal_type",
                CheckStatus::Warn,
                "Environment",
                "Terminal",
                "TERM=dumb",
                "rich UI intentionally degrades",
                false,
            ));
        } else {
            let val = if term.is_empty() { "unknown" } else { &term };
            checks.push(make_check(
                "terminal_type",
                CheckStatus::Pass,
                "Environment",
                "Terminal",
                val,
                "",
                false,
            ));
        }
        let colorterm = env::var("COLORTERM").unwrap_or_default();
        if !colorterm.is_empty() {
            checks.push(make_check(
                "color_capability",
                CheckStatus::Pass,
                "Environment",
                "Color capability",
                &colorterm,
                "",
                false,
            ));
        } else {
            checks.push(make_check(
                "color_capability",
                CheckStatus::Warn,
                "Environment",
                "Color capability",
                "unknown",
                "COLORTERM is unset; truecolor depends on the client terminal",
                false,
            ));
        }
    }

    if let Some(active_theme) = read_trimmed_file(&state.join("theme")) {
        let found = paths
            .velm_local_themes()
            .join(format!("{active_theme}.json"))
            .is_file()
            || paths
                .velm_themes()
                .join(format!("{active_theme}.json"))
                .is_file()
            || source
                .join("dot_config")
                .join("velm")
                .join("themes")
                .join(format!("{active_theme}.json"))
                .is_file();
        if found {
            checks.push(make_check(
                "active_theme",
                CheckStatus::Pass,
                "Configuration",
                "Theme",
                &active_theme,
                "",
                false,
            ));
        } else {
            checks.push(make_check(
                "active_theme",
                CheckStatus::Warn,
                "Configuration",
                "Theme",
                &active_theme,
                "recorded theme manifest is missing; run velm theme obsidian-slate",
                false,
            ));
        }
    }

    if source.join(".git").exists() {
        checks.push(make_check(
            "git_source",
            CheckStatus::Pass,
            "Safety",
            "Installed source",
            "Git-backed",
            "",
            false,
        ));
    } else {
        checks.push(make_check(
            "git_source",
            CheckStatus::Warn,
            "Safety",
            "Installed source",
            "static",
            "installed source is not Git-backed; automatic source update is unavailable",
            false,
        ));
    }
    if state.join("deps-pending").is_file() {
        checks.push(make_check(
            "deps_manifest",
            CheckStatus::Warn,
            "Safety",
            "Dependencies",
            "pending",
            "source update changed dependency pins; run velm deps sync",
            false,
        ));
    } else {
        checks.push(make_check(
            "deps_manifest",
            CheckStatus::Pass,
            "Safety",
            "Dependencies",
            "synchronized",
            "",
            false,
        ));
    }

    if !quick {
        #[cfg(not(windows))]
        let smoke = source.join("tests").join("smoke.sh");
        #[cfg(windows)]
        let smoke = source.join("tests").join("smoke.ps1");
        if smoke.is_file() {
            #[cfg(not(windows))]
            let ok = Command::new("bash")
                .arg(&smoke)
                .arg("--source-only")
                .output()
                .is_ok_and(|o| o.status.success());
            #[cfg(windows)]
            let ok = find_on_path("pwsh").is_some_and(|pwsh| {
                Command::new(pwsh)
                    .args(["-NoLogo", "-NoProfile", "-File"])
                    .arg(&smoke)
                    .output()
                    .is_ok_and(|o| o.status.success())
            });
            if ok {
                checks.push(make_check(
                    "source_smoke",
                    CheckStatus::Pass,
                    "Safety",
                    "Installed source smoke",
                    "passes",
                    "",
                    false,
                ));
            } else {
                checks.push(make_check(
                    "source_smoke",
                    CheckStatus::Fail,
                    "Safety",
                    "Installed source smoke",
                    "failed",
                    "installed source smoke tests failed",
                    false,
                ));
            }
        }
    }

    let pass = checks.iter().filter(|c| c.status == "pass").count();
    let warning = checks.iter().filter(|c| c.status == "warn").count();
    let failure = checks.iter().filter(|c| c.status == "fail").count();

    DoctorReport {
        command: "doctor",
        profile: clean_text(&profile),
        quick,
        summary: DoctorSummary {
            checks: checks.len(),
            pass,
            warning,
            failure,
        },
        checks,
    }
}

fn check_omp_theme(theme_path: &Path) -> CheckItem {
    if !theme_path.is_file() {
        return make_check(
            "omp_theme",
            CheckStatus::Warn,
            "Configuration",
            "Oh My Posh theme",
            "missing",
            "theme is absent",
            false,
        );
    }
    let valid_json = fs::read_to_string(theme_path)
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        .is_some();
    if !valid_json {
        return make_check(
            "omp_theme",
            CheckStatus::Fail,
            "Configuration",
            "Oh My Posh theme",
            "invalid",
            "theme JSON is invalid",
            false,
        );
    }
    #[cfg(not(windows))]
    if let Some(omp_bin) = find_on_path("oh-my-posh") {
        let renders = Command::new(omp_bin)
            .args(["print", "primary", "--config"])
            .arg(theme_path)
            .args(["--shell", "uni"])
            .output()
            .is_ok_and(|o| o.status.success());
        if renders {
            return make_check(
                "omp_theme",
                CheckStatus::Pass,
                "Configuration",
                "Oh My Posh theme",
                "renders",
                "",
                false,
            );
        }
        return make_check(
            "omp_theme",
            CheckStatus::Fail,
            "Configuration",
            "Oh My Posh theme",
            "invalid",
            "theme could not be rendered",
            false,
        );
    }
    make_check(
        "omp_theme",
        CheckStatus::Pass,
        "Configuration",
        "Oh My Posh theme",
        "JSON parses",
        "",
        false,
    )
}

#[cfg(not(windows))]
fn collect_ext_files(dir: &Path, ext: &str, out: &mut Vec<PathBuf>) {
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        let p = entry.path();
        if let Ok(ft) = entry.file_type() {
            if ft.is_dir() {
                collect_ext_files(&p, ext, out);
            } else if ft.is_file() && p.extension().is_some_and(|e| e == ext) {
                out.push(p);
            }
        }
    }
}

pub fn render_doctor(
    report: &DoctorReport,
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
            writeln!(out, "meta\tquick\t{}", u8::from(report.quick))?;
            for c in &report.checks {
                writeln!(
                    out,
                    "check\t{}\t{}\t{}\t{}\t{}\t{}",
                    c.status, c.id, c.section, c.label, c.value, c.detail
                )?;
            }
            writeln!(
                out,
                "summary\t{}\t{}\t{}\t{}",
                report.summary.checks,
                report.summary.pass,
                report.summary.warning,
                report.summary.failure
            )
        }
        OutputFormat::Human => {
            let r = Renderer::new(OutputFormat::Human, color, paths);
            r.title(out, "doctor")?;
            if report.summary.warning == 0 && report.summary.failure == 0 && !verbose {
                let theme = read_trimmed_file(&paths.velm_state().join("theme"))
                    .unwrap_or_else(|| "obsidian-slate".to_string());
                r.row(out, "Profile", &report.profile, Tone::Text)?;
                r.row(out, "Engine", &format!("native {}", env!("CARGO_PKG_VERSION")), Tone::Accent)?;
                r.row(out, "Theme", &theme, Tone::Text)?;
                return r.outcome(
                    out,
                    Tone::Success,
                    &format!("Healthy · {} checks", report.summary.checks),
                );
            }
            if verbose {
                let shell = env::var("SHELL")
                    .ok()
                    .and_then(|s| s.rsplit('/').next().map(str::to_string))
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| {
                        if cfg!(windows) {
                            "PowerShell".to_string()
                        } else {
                            "unknown".to_string()
                        }
                    });
                let term = env::var("TERM")
                    .ok()
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| std::env::consts::OS.to_string());
                r.meta(out, &format!("{} · {shell} · {term}", report.profile))?;
                for section in ["Shell", "Tools", "Safety", "Configuration", "Environment"] {
                    let rows: Vec<&CheckItem> = report
                        .checks
                        .iter()
                        .filter(|c| c.status == "pass" && c.section == section)
                        .collect();
                    if !rows.is_empty() {
                        r.section(out, section)?;
                        for row in rows {
                            r.row(out, &row.label, &row.value, Tone::Text)?;
                        }
                    }
                }
            } else {
                for section in ["Shell", "Tools"] {
                    let rows: Vec<&CheckItem> = report
                        .checks
                        .iter()
                        .filter(|c| c.status == "pass" && c.section == section && c.inventory)
                        .collect();
                    if !rows.is_empty() {
                        r.section(out, section)?;
                        for row in rows {
                            r.row(out, &row.label, &row.value, Tone::Text)?;
                        }
                    }
                }
            }

            let attention: Vec<&CheckItem> = report
                .checks
                .iter()
                .filter(|c| c.status != "pass")
                .collect();
            if !attention.is_empty() {
                r.section(out, "Attention")?;
                for row in attention {
                    let msg = if row.detail.is_empty() {
                        row.value.as_str()
                    } else {
                        row.detail.as_str()
                    };
                    r.attention(out, row.status == "fail", &row.label, msg)?;
                }
            }

            let issues = report.summary.warning + report.summary.failure;
            if report.summary.failure > 0 {
                r.outcome(
                    out,
                    Tone::Danger,
                    &format!(
                        "{} checks · {} warnings · {} failures",
                        report.summary.checks, report.summary.warning, report.summary.failure
                    ),
                )?;
            } else if issues > 0 {
                r.outcome(
                    out,
                    Tone::Warning,
                    &format!("{} checks · {issues} need attention", report.summary.checks),
                )?;
            } else {
                r.outcome(
                    out,
                    Tone::Success,
                    &format!("{} checks · healthy", report.summary.checks),
                )?;
            }
            if report.checks.iter().any(|c| c.id == "deps_manifest" && c.status != "pass") {
                r.hint(out, "velm deps sync")?;
            } else if report.checks.iter().any(|c| c.id == "active_theme" && c.status != "pass") {
                r.hint(out, "velm theme obsidian-slate")?;
            }
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_semver_from_various_tool_outputs() {
        assert_eq!(extract_semver_token("git version 2.51.0"), "2.51.0");
        assert_eq!(extract_semver_token("chezmoi version v2.72.2"), "v2.72.2");
        assert_eq!(extract_semver_token("0.74.4 (fixture)"), "0.74.4");
        assert_eq!(extract_semver_token("zsh 5.9 (x86_64-test)"), "5.9");
    }
}
