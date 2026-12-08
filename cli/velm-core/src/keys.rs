#[cfg(not(windows))]
use std::env;
use std::io::{self, Write};

use serde::Serialize;

use crate::paths::{find_on_path, VelmPaths};
use crate::ui::{ColorMode, OutputFormat, Renderer, Tone};

#[derive(Debug, Clone, Serialize)]
pub struct KeyEntry {
    pub section: &'static str,
    pub binding: &'static str,
    pub action: &'static str,
    #[serde(skip_serializing)]
    pub available: bool,
}

#[derive(Debug, Serialize)]
struct KeysJson<'a> {
    command: &'static str,
    keys: &'a [KeyEntry],
}

pub fn collect_keys() -> Vec<KeyEntry> {
    let has_atuin = find_on_path("atuin").is_some();
    let has_fzf = find_on_path("fzf").is_some();
    let has_zoxide = find_on_path("zoxide").is_some();
    let has_eza = find_on_path("eza").is_some();
    let has_yazi = find_on_path("yazi").is_some();
    let has_lazygit = find_on_path("lazygit").is_some();

    #[cfg(windows)]
    {
        vec![
            KeyEntry {
                section: "Editing",
                binding: "Left / Right",
                action: "Move cursor; Right at end-of-line accepts inline suggestion",
                available: true,
            },
            KeyEntry {
                section: "Editing",
                binding: "Ctrl+Left / Right",
                action: "Move by word; Ctrl+Right accepts next suggested word",
                available: true,
            },
            KeyEntry {
                section: "History & Search",
                binding: "Up / Down",
                action: "Prefix-aware shell history search",
                available: true,
            },
            KeyEntry {
                section: "History & Search",
                binding: "Ctrl+R",
                action: "Atuin fuzzy command history search",
                available: has_atuin,
            },
            KeyEntry {
                section: "History & Search",
                binding: "Ctrl+T",
                action: "Fuzzy file insertion with bat preview",
                available: has_fzf,
            },
            KeyEntry {
                section: "History & Search",
                binding: "Alt+C",
                action: "Fuzzy directory jump with eza tree preview",
                available: has_fzf,
            },
            KeyEntry {
                section: "Navigation",
                binding: "z <query>",
                action: "Frecency directory jump via zoxide",
                available: has_zoxide,
            },
            KeyEntry {
                section: "Navigation",
                binding: "l / la / ll / lt",
                action: "Styled eza listings (native ls/dir stay unchanged)",
                available: has_eza,
            },
            KeyEntry {
                section: "Navigation",
                binding: ".. / ... / ....",
                action: "Quick parent directory traversal",
                available: true,
            },
            KeyEntry {
                section: "Workbench",
                binding: "Alt+V",
                action: "Open velm interactive palette & live Theme Studio",
                available: true,
            },
            KeyEntry {
                section: "Workbench",
                binding: "yy",
                action: "Open Yazi file manager and cd on exit",
                available: has_yazi,
            },
            KeyEntry {
                section: "Workbench",
                binding: "lazygit",
                action: "Open themed Git TUI",
                available: has_lazygit,
            },
        ]
    }

    #[cfg(not(windows))]
    {
        let has_tmux = env::var_os("TMUX").is_some() || find_on_path("tmux").is_some();
        let has_ghostty = env::var("TERM_PROGRAM")
            .ok()
            .is_some_and(|v| v.eq_ignore_ascii_case("ghostty"))
            || find_on_path("ghostty").is_some();
        let has_btop = find_on_path("btop").is_some();
        let has_sudo = find_on_path("sudo").is_some();

        vec![
            KeyEntry {
                section: "Editing",
                binding: "Left / Right",
                action: "Move cursor; Right at end-of-line accepts inline suggestion",
                available: true,
            },
            KeyEntry {
                section: "Editing",
                binding: "Ctrl+Left / Right",
                action: "Move by word; Ctrl+Right accepts next suggested word",
                available: true,
            },
            KeyEntry {
                section: "Editing",
                binding: "Esc Esc",
                action: "Toggle sudo prefix on the current or previous command (Zsh)",
                available: has_sudo,
            },
            KeyEntry {
                section: "History & Search",
                binding: "Up / Down",
                action: "Prefix-aware shell history search",
                available: true,
            },
            KeyEntry {
                section: "History & Search",
                binding: "Ctrl+R",
                action: "Atuin fuzzy command history search",
                available: has_atuin,
            },
            KeyEntry {
                section: "History & Search",
                binding: "Tab",
                action: "Completion menu via fzf-tab with live previews (Zsh)",
                available: has_fzf,
            },
            KeyEntry {
                section: "History & Search",
                binding: "Ctrl+T",
                action: "Fuzzy file insertion with bat preview",
                available: has_fzf,
            },
            KeyEntry {
                section: "History & Search",
                binding: "Alt+C",
                action: "Fuzzy directory jump with eza tree preview",
                available: has_fzf,
            },
            KeyEntry {
                section: "Navigation",
                binding: "z <query>",
                action: "Frecency directory jump via zoxide",
                available: has_zoxide,
            },
            KeyEntry {
                section: "Navigation",
                binding: "l / la / ll / lt",
                action: "Styled eza listings (native ls stays unchanged)",
                available: has_eza,
            },
            KeyEntry {
                section: "Navigation",
                binding: ".. / ... / ....",
                action: "Quick parent directory traversal",
                available: true,
            },
            KeyEntry {
                section: "Terminal & tmux",
                binding: "Ctrl+Shift+Up/Down",
                action: "Jump between prompts (Ghostty)",
                available: has_ghostty,
            },
            KeyEntry {
                section: "Terminal & tmux",
                binding: "Prefix + | / -",
                action: "Split tmux pane horizontally / vertically in current path",
                available: has_tmux,
            },
            KeyEntry {
                section: "Terminal & tmux",
                binding: "Prefix + h/j/k/l",
                action: "Move across tmux panes (Shift+H/J/K/L resizes)",
                available: has_tmux,
            },
            KeyEntry {
                section: "Terminal & tmux",
                binding: "Prefix + f",
                action: "Fuzzy tmux session switcher popup",
                available: has_tmux && has_fzf,
            },
            KeyEntry {
                section: "Terminal & tmux",
                binding: "Prefix + r",
                action: "Reload tmux configuration",
                available: has_tmux,
            },
            KeyEntry {
                section: "Workbench",
                binding: "Alt+V",
                action: "Open velm interactive palette & live Theme Studio",
                available: true,
            },
            KeyEntry {
                section: "Workbench",
                binding: "yy",
                action: "Open Yazi file manager and cd on exit",
                available: has_yazi,
            },
            KeyEntry {
                section: "Workbench",
                binding: "lazygit",
                action: "Open themed Git TUI",
                available: has_lazygit,
            },
            KeyEntry {
                section: "Workbench",
                binding: "btop",
                action: "Open themed system monitor",
                available: has_btop,
            },
        ]
    }
}

pub fn render_keys(
    entries: &[KeyEntry],
    format: OutputFormat,
    color: ColorMode,
    paths: &VelmPaths,
    out: &mut impl Write,
) -> io::Result<()> {
    match format {
        OutputFormat::Json => {
            let payload = KeysJson {
                command: "keys",
                keys: entries,
            };
            let s = serde_json::to_string(&payload).map_err(io::Error::other)?;
            writeln!(out, "{s}")
        }
        OutputFormat::Plain => {
            for e in entries {
                writeln!(out, "key\t{}\t{}\t{}", e.section, e.binding, e.action)?;
            }
            Ok(())
        }
        OutputFormat::Human => {
            let r = Renderer::new(OutputFormat::Human, color, paths);
            r.title(out, "keys")?;
            let mut last_section = "";
            for e in entries {
                if e.section != last_section {
                    r.section(out, e.section)?;
                    last_section = e.section;
                }
                if e.available {
                    r.row(out, e.binding, e.action, Tone::Text)?;
                } else {
                    r.row(
                        out,
                        e.binding,
                        &format!("{} (tool not installed)", e.action),
                        Tone::Muted,
                    )?;
                }
            }
            Ok(())
        }
    }
}
