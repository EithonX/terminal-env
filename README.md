# velm

Cross-platform terminal workbench for Windows, macOS, and Linux.

Native PowerShell 7 on Windows and Zsh on macOS/Linux, backed by a fast pure-Rust `velm` CLI with OKLCH-verified themes, project context, zero-config task running, workspaces, SSH guardrails, an interactive TUI palette (`Alt+V`), and transactional rollback.

![velm themes](docs/media/themes.svg)

## Install

### Windows 10/11

```powershell
irm https://raw.githubusercontent.com/EithonX/velm/master/bootstrap.ps1 | iex
```

Requires Windows 10 2004+ (build 19041) for Windows Terminal. Windows 11 Arm64 uses native Arm64 binaries where published. In VS Code, set `terminal.integrated.fontFamily` to `'MonaspiceNe Nerd Font', monospace`.

### macOS and Linux

```sh
curl -fsSL https://raw.githubusercontent.com/EithonX/velm/master/bootstrap.sh | bash
```

Supports macOS (Homebrew) and Linux (`apt`, `dnf`, `pacman`, `zypper`). Headless/SSH Linux selects the `server` profile automatically; desktop selects `workstation`. Do not run with `sudo`—the installer asks for elevation only for system packages.

Pin a release tag or override defaults via environment variables:

```sh
VELM_TAG=v2.0.0 VELM_PROFILE=server curl -fsSL https://raw.githubusercontent.com/EithonX/velm/master/bootstrap.sh | bash
```

To inspect before running, clone the repo and run `./install.sh --dry-run` or `.\install.ps1 -DryRun`.

## What you get

- **Shells:** PowerShell 7 + PSReadLine (Windows); Zsh + history-first autosuggestions + `fzf-tab` (macOS/Linux).
- **Interactive Workbench (`Alt+V`):** Five-tab Ratatui command palette (`velm ui`) unifying Workspaces, Project Tasks, SSH Hosts, Live Theme Studio (real-time OSC preview + WCAG/OKLCH audit, `Esc` to revert), and System Health/Drift.
- **Project Intelligence:** Repo-bounded `velm context` (zero-fork `.git/HEAD`, parallel offline Node/Python/Go/Rust probes), zero-config `velm run` task runner (`package.json`, `Makefile`, `justfile`, `Cargo.toml`, `mise.toml`, `pyproject.toml`), and `velm ws` workspace switching with fail-closed SHA-256 trust for `.velm.toml` layouts.
- **SSH Control Plane:** `velm ssh` (`~/.ssh/config` + `Include` parser, `prod`/`staging` session OSC guardrails with automatic restore on disconnect, and non-secret `velm ssh sync <host>` remote preference sync).
- **Themes:** Four OKLCH-verified dark and light themes (`obsidian-slate`, `alabaster-slate`, `carbon-amber`, `nordic-ink`) + `~/.config/velm/local-themes/*.json`, atomic surface generation under `~/.config/velm/generated/`, native semantic `LS_COLORS`, `.tmTheme` generation, `velm theme auto`, and `velm theme check`.
- **Safety:** Standard commands stay untouched (`ls` is still `ls`, `rm` is still `rm`). Shell startup does zero network work, optional tools fail open, and installs/updates/rollbacks remain fail-closed and reversible.

Machine-local overrides survive updates in `~/.config/velm/local.{zsh,ps1,ghostty,tmux.conf}`.

## Everyday commands

```sh
velm ui                     # interactive workbench palette & Theme Studio (Alt+V)
velm status                 # one-screen workbench, theme, safety & workspace overview
velm ws                     # discover, pin, and switch project workspaces
velm run [task]             # discover and run repository tasks
velm ssh [host]             # launch SSH hosts with prod/staging guardrails
velm ssh sync <host>        # sync theme & non-secret prefs to a remote server
velm theme pick             # open live Theme Studio (or: list | auto | check | <name>)
velm context                # inspect detected project runtimes and provenance
velm diff                   # inspect drift in static managed configuration files
velm doctor                 # parallel health check (--verbose, --format plain|json)
velm keys                   # environment-aware shortcut reference
velm update --check         # check/apply Git config updates
velm deps status            # compare installed binaries/plugins to versions.env
velm deps sync              # reconcile pinned dependencies
velm backup                 # create manual archive (--with-history)
velm rollback --dry-run     # preview/restore previous managed commit
velm version                # show release, revision, branch, and profile
```

`velm` includes `<Tab>` completion on Zsh and PowerShell and respects `NO_COLOR` and `TERM=dumb`.

## Daily keys

| Key | Action |
|---|---|
| `Alt+V` | Open `velm ui` interactive workbench palette & Theme Studio |
| `←` / `→` | Move cursor; `→` at end-of-line accepts inline suggestion |
| `Ctrl+←` / `Ctrl+→` | Move by word; `Ctrl+→` accepts next suggested word |
| `↑` / `↓` | Prefix-aware history |
| `Ctrl+R` | Atuin history search |
| `Tab` | `fzf-tab` completion with file, Git, and process previews (Zsh) |
| `Ctrl+T` / `Alt+C` | Fuzzy file insert (`bat` preview) / directory jump (`eza` tree preview) |
| `Esc Esc` | Toggle `sudo` prefix (Zsh) |
| `yy` | Open Yazi and `cd` on exit |

## Backups and recovery

Manual backups (`velm backup`) are never auto-pruned; installer transactions keep the last three snapshots plus your original pre-install backup.

Uninstall runs from the managed source and restores your pre-install snapshot by default (`--no-restore` skips restoration; system packages and history databases are preserved):

```sh
~/.local/share/velm/source/uninstall.sh --dry-run
~/.local/share/velm/source/uninstall.sh
```

```powershell
pwsh -File "$HOME\.local\share\velm\source\uninstall.ps1" --dry-run
pwsh -File "$HOME\.local\share\velm\source\uninstall.ps1"
```

## Documentation

- [Architecture](ARCHITECTURE.md)
- [Security](SECURITY.md)
- [Contributing](CONTRIBUTING.md)
- [Changelog](CHANGELOG.md)

MIT licensed.
