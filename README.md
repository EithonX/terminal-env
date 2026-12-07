# velm

Cross-platform terminal configuration for Windows, macOS, and Linux.

PowerShell 7 on Windows, Zsh on macOS and Linux, with shared themes, history, fuzzy search, diagnostics, and transactional rollback.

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
VELM_TAG=v1.0.0 VELM_PROFILE=server curl -fsSL https://raw.githubusercontent.com/EithonX/velm/master/bootstrap.sh | bash
```

To inspect before running, clone the repo and run `./install.sh --dry-run` or `.\install.ps1 -DryRun`.

## What you get

- **Shells:** PowerShell 7 + PSReadLine (Windows); Zsh + history-first autosuggestions + `fzf-tab` (macOS/Linux).
- **Prompt & search:** Oh My Posh (with >2s command duration, background jobs, and repo-bounded Node/Python/Go/Rust context), Atuin (`Ctrl+R`), `fzf` + `fd` + `bat` + `eza` previews, `zoxide`, and `delta`.
- **Workbench:** Themed `lazygit`, `yazi` (`yy` cd-on-exit), `btop`, `tmux`, Ghostty, Windows Terminal fragment + tab icon, and optional cached `mise` activation.
- **Themes:** `obsidian-slate`, `alabaster-slate`, `carbon-amber`, and `nordic-ink`, plus custom manifests in `~/.config/velm/local-themes/*.json`.
- **Safety:** Standard commands stay untouched (`ls` is still `ls`, `rm` is still `rm`). Shell startup does zero network work, optional tools fail open, and installs/updates roll back automatically on failure.

Machine-local overrides survive updates in `~/.config/velm/local.{zsh,ps1,ghostty,tmux.conf}`.

## Everyday commands

```sh
velm doctor                 # health check (--verbose, --format plain|json)
velm theme list             # list built-in and local themes
velm theme alabaster-slate  # switch theme live across terminal and tools
velm keys                   # shortcut reference
velm context                # inspect detected project runtimes and sources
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
