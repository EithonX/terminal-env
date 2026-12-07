# velm

A fast, cohesive, transactional terminal workbench for Windows, macOS, and Linux.

Native PowerShell 7 or Zsh, curated dark and light themes that switch atomically across your entire stack, dynamic SSH/command tab titles, repository-bounded toolchain context, and 100% reversible installs and rollbacks.

![velm editorial themes](docs/media/themes.svg)

## Install

The bootstrap acquires only Git (and Homebrew on macOS when missing), clones an updateable branch or pinned release tag, and hands off to the transactional installer (`Preflight → Plan → Apply → Verify → Finish`).

### Windows 10/11

Open PowerShell and run:

```powershell
irm https://raw.githubusercontent.com/EithonX/velm/master/bootstrap.ps1 | iex
```

Windows 10 workstation installs require version 2004 (build 19041) or newer for Windows Terminal. Windows 11 Arm64 uses native Arm64 binaries for `oh-my-posh`, `fzf`, and `chezmoi`. The bootstrap repairs WinGet when needed without permanently changing execution policy.

VS Code renders its integrated terminal separately from Windows Terminal; set `terminal.integrated.fontFamily` to `'MonaspiceNe Nerd Font', monospace`.

### macOS

```sh
curl -fsSL https://raw.githubusercontent.com/EithonX/velm/master/bootstrap.sh | bash
```

### Linux (Ubuntu/Debian, Fedora/RHEL, Arch, openSUSE)

```sh
curl -fsSL https://raw.githubusercontent.com/EithonX/velm/master/bootstrap.sh | bash
```

SSH and headless Linux sessions automatically select the `server` profile; desktop Linux selects `workstation`. Do **not** run the bootstrap or installer with `sudo`—elevation is requested only for system packages.

### Options and pinned releases

Set `VELM_PROFILE`, `VELM_BRANCH`, `VELM_TAG`, or `VELM_REPO` before running the bootstrap, or download and inspect the installer locally:

```sh
VELM_TAG=v1.0.0 curl -fsSL https://raw.githubusercontent.com/EithonX/velm/master/bootstrap.sh | bash
```

Both installers support read-only dry runs (`--dry-run` / `-DryRun`), machine-readable output (`--format human|plain|json`), color policy (`--color auto|always|never`), `--quiet`, and `--verbose`. A failed apply or verification automatically restores the pre-install snapshot.

## What you get

- **Native shells, zero bloat:** PowerShell 7 + PSReadLine on Windows; Zsh + history-first async autosuggestions + `fzf-tab` on macOS and Linux.
- **Cohesive visual system:** 4 WCAG-checked dark and light themes (`obsidian-slate`, `alabaster-slate`, `carbon-amber`, `nordic-ink`) plus custom user themes under `~/.config/velm/local-themes/*.json`.
- **Dynamic tab chrome:** Live OSC 0 tab titles (`api`, `ssh · prod-01`, `lazygit · api`), working-directory sync for split panes (OSC 9;9 / OSC 7), custom Windows Terminal tab icon and blended `tabColor`, Ghostty texture healing, and tmux 1-based vi ergonomics.
- **Curated workbench:** Oh My Posh (with threshold-gated `executiontime` and background job count), Atuin, `fzf` + `fd` + `bat` + `eza` previews, themed `delta` diffs, `zoxide`, themed `lazygit`, `yazi` (`yy` cd-on-exit), `btop`, and optional cached `mise` activation.
- **Core commands stay core commands:** `ls` stays `ls`; `rm` stays `rm`. Rich alternatives are explicit (`l`, `la`, `ll`, `lt`, `yy`, `bat`, `rg`).
- **Fail-open interactive shell, fail-closed mutations:** No network calls on shell startup; broken optional tools degrade cleanly to a styled fallback prompt.

## Everyday commands

```sh
velm doctor
velm theme list
velm theme alabaster-slate
velm keys
velm context
velm update --check
velm deps status
velm backup
velm rollback --dry-run
velm version
```

`velm` ships with native `<Tab>` completion on both Zsh and PowerShell (including dynamic completion of installed and user-local themes). Every command shares consistent `--format human|plain|json`, `--color auto|always|never`, `--quiet`, and `NO_COLOR` / `TERM=dumb` contracts.

## Themes and customization

Switch themes atomically across Oh My Posh, Windows Terminal, Ghostty (live reload), tmux (live reload), Atuin, `vivid`, `fzf`, `eza`, `delta`, `lazygit`, `yazi`, `btop`, Zsh, and PowerShell:

```sh
velm theme list
velm theme alabaster-slate
velm theme carbon-amber
velm theme nordic-ink
velm theme obsidian-slate
```

Drop any custom `<name>.json` manifest into `~/.config/velm/local-themes/` to add personal themes that survive `velm update`. Machine-local overrides stay untouched across updates in:

- `~/.config/velm/local.zsh` (Zsh)
- `~/.config/velm/local.ps1` (PowerShell)
- `~/.config/velm/local.ghostty` (Ghostty)
- `~/.config/velm/local.tmux.conf` (tmux)

## Daily keys

Run `velm keys` anytime inside the terminal for the full cheat sheet.

| Key | Action |
|---|---|
| `←` / `→` | Move cursor; at end-of-line `→` accepts the full inline suggestion |
| `Ctrl+←` / `Ctrl+→` | Move by word; at end-of-line `Ctrl+→` accepts the next suggested word |
| `↑` / `↓` | Prefix-aware shell history |
| `Ctrl+R` | Atuin fuzzy history search |
| `Tab` | Completion via `fzf-tab` with live file, Git, and process previews (Zsh) |
| `Ctrl+T` | Fuzzy file insertion with `bat` preview |
| `Alt+C` | Fuzzy directory jump with `eza` tree preview |
| `Esc Esc` | Toggle `sudo` prefix on the current or previous command (Zsh) |
| `yy` | Open Yazi file manager and `cd` to the selected directory on exit |

## Updates and dependencies

Configuration updates and third-party binary pins are intentionally separate:

```sh
velm update --check
velm update
velm deps status
velm deps sync
```

`velm update` fast-forwards the installed Git source, validates the incoming tree, applies managed configs, and re-applies your active theme—rolling back automatically if verification fails. `velm deps sync` reconciles pinned tools and plugins against `versions.env` (with optional offline SHA-256 verification via `checksums.env` and `scripts/lock-checksums.sh`).

## Project context

Runtime metadata appears in the prompt only when authoritative declarations exist inside the current Git repository (`.nvmrc`, `package.json`, `.python-version`, `pyproject.toml`, `go.mod`/`go.work`, `rust-toolchain.toml`, `Cargo.toml`, `.tool-versions`, `mise.toml`), or when an active Python virtualenv or non-base Conda environment is on `PATH`. Conflicting selectors surface explicitly instead of guessing.

```sh
velm context
velm context --format json
```

## Diagnostics

`velm doctor` collapses a healthy run to a single line and expands warnings/failures into an `Attention` section:

```sh
velm doctor
velm doctor --verbose
velm doctor --format plain
velm doctor --format json
```

## Backups and recovery

```sh
velm backup
velm backup --with-history
velm rollback --dry-run
velm rollback
```

Manual backups are never auto-pruned (`velm backup` prints only the archive path by default for scripting). Installer transactions retain the newest three successful snapshots plus the original pre-install restore point.

Uninstall runs directly from the managed source so recovery stays available even if managed shims are damaged:

macOS / Linux:

```sh
~/.local/share/velm/source/uninstall.sh --dry-run
~/.local/share/velm/source/uninstall.sh
```

Windows:

```powershell
pwsh -File "$HOME\.local\share\velm\source\uninstall.ps1" --dry-run
pwsh -File "$HOME\.local\share\velm\source\uninstall.ps1"
```

Uninstall validates and restores your pre-install snapshot by default (`--no-restore` skips restoration explicitly) and preserves system packages and history databases.

## Profiles and platforms

- **Profiles:** `workstation` (full stack, TUIs, fonts), `server` (headless/SSH + tmux, no local fonts), `minimal` (lightweight recovery foundation).
- **Platforms:** Windows 10/11 (WinGet + PowerShell 7 + Windows Terminal), macOS (Homebrew + Ghostty), Linux (`apt`, `dnf`, `pacman`, `zypper`).

## Recording demos

Reproducible VHS tape definitions live in `docs/media/` (`overview.tape`, `themes.tape`, `safety.tape`). Regenerate the SVG theme preview locally or record animated GIFs in an isolated sandbox via:

```sh
python3 ./docs/media/render_theme_card.py
bash ./scripts/render-demos.sh
```

You can also trigger the `demos` GitHub Actions workflow manually to render all GIFs on a clean Linux runner without installing VHS locally.

## Documentation

- [Architecture](ARCHITECTURE.md)
- [Security](SECURITY.md)
- [Contributing](CONTRIBUTING.md)
- [Changelog](CHANGELOG.md)

MIT licensed.
