# Changelog

All notable changes to velm are documented in this file.

## [Unreleased]

## [2.0.1] - 2026-12-08

### Fixed
- Compiled `velm --version` now reports its own `CARGO_PKG_VERSION` directly (and succeeds even when `HOME` is unset) instead of reading `source/VERSION`, fixing `velm deps` mismatches during upgrades.
- Fixed Windows `velm deps sync` to stream live progress in human mode, check `install.ps1` exit codes, use unique `velm.exe.old.<pid>` rename-aside slots, and invoke `velm.exe theme` instead of legacy `theme.ps1`.
- Fixed `BAT_THEME` refresh in `profile.ps1` when `bat` is installed without `delta`, unified `$global:VelmCommandExitCode` / `$LASTEXITCODE` propagation across PowerShell sessions, guarded all remaining `Get-Content -Raw` `.Trim()` calls (including `Restore-Transaction`), and added `--force` flag parity to fallback `update` scripts.

## [2.0.0] - 2026-12-08

### Added
- Dedicated `cli/velm-tui` crate (`ratatui` + `crossterm`) powering **`velm ui`** (bound to **`Alt+V`** in Zsh and PowerShell) and **`velm theme pick`**: a five-tab keyboard-first workbench palette unifying **Workspaces**, **Project Tasks**, **SSH Hosts**, **Live Theme Studio** (real-time OSC preview + WCAG/OKLCH/ANSI audit readout with clean `Esc` revert), and **System Status/Health/Drift**.
- Native `velm` binary provisioning in `scripts/install-tools-unix.sh` (`~/.local/libexec/velm/velm`) and `install.ps1` (`~/.local/bin/velm.exe` with Windows rename-aside upgrades) supporting both pinned `VELM_BIN_VERSION` release downloads (with SHA-256 verification) and `VELM_LOCAL_BIN` local/CI overrides, with full transactional rollback and uninstall cleanup.
- Bumped `schema_version` to `10` across templates, installers, and shell profiles.

### Changed
- Updated pinned dependencies in `versions.env`: `chezmoi` `2.74.2`, `oh-my-posh` `33.4.2`, `atuin` `18.26.0`, `fzf` `0.75.0`, and full 40-character `zsh-autosuggestions` commit SHA (`e52ee8ca55bcc56a17c828767a3f98f22a68d4eb`).
- Upgraded `velm diff` to prefix/suffix-trimmed LCS line diffing, wired native prompt context calls (`90-prompt.zsh` and `context.ps1`), connected generated `velm.tmTheme` to `bat`/`delta`, and added `velm theme layout compact|two-line`.
- Hardened safety across uninstall/rollback (preserving user `local.*`, `local-themes/`, `workspaces.toml`, `hosts.toml`), crash-safe backup-aside `atomic_write`, zero-shell `velm run`, remote pre-sync backups and `prod` confirmation in `velm ssh sync`, command preview on `velm ws trust`, and drift-checked `velm update`.

### Fixed
- Fixed PowerShell `velm.ps1` `if (Invoke-VelmNativeCommand ...)` stdout capture and `$LASTEXITCODE` fresh-shell directive handling, plus Windows `rust-windows` CI doctor exit-code handling.

## [1.3.0] - 2026-12-08

### Added
- Bounded shell-directive protocol (`VELM_DIRECTIVE_FILE`) for Zsh and PowerShell supporting safe `cd`, `reload-theme`, and `title` parent-shell mutations with zero `eval` and zero overhead on read-only commands.
- `velm ws` (`list`, `open`, `<name>`, `pin`, `unpin`, `trust`, `untrust`) workspace switcher with parallel Git repo discovery, live `velm context` runtime badges, fail-closed SHA-256 trust for `.velm.toml` workspace layouts (pure-Rust SHA-256, zero added crates), tmux session orchestration on Unix, and Windows Terminal multi-pane / in-tab switching on Windows.
- `velm ssh` (`list`, `connect`, `<host>`, `sync`) SSH workbench with recursive `Include`-aware `~/.ssh/config` parsing, `~/.config/velm/hosts.toml` + heuristic `prod`/`staging`/`dev` visual guardrails (session-scoped OSC tint with guaranteed restore on disconnect), and strictly non-secret remote preference sync (`--bootstrap`, `--dry-run`, `--tag`).

## [1.2.0] - 2026-12-08

### Added
- Native pure-Rust lifecycle commands in `velm-core` / `velm`: parallel `doctor`, `deps` (`status|check|sync`), `backup` (pure-std UTC timestamping), and fail-closed transactional `update` and `rollback`.
- `velm run [task]` zero-config, repo-bounded project task runner discovering tasks from `package.json` (`pnpm`/`bun`/`yarn`/`npm` lockfile-aware), `Makefile`, `justfile`, `Cargo.toml`, `mise.toml`, and `pyproject.toml` with explicit disambiguation and command preview.
- `velm diff` transparent managed-config drift inspector comparing static managed files against `$HOME` while excluding theme-mutated surfaces, `generated/*`, and `local.*` overrides.
- Expanded hybrid native-binary dispatch across all `velm` subcommands on Unix and Windows (`VELM_BACKEND=script` fallback preserved) and added full Rust parity checks across `doctor`, `deps`, `backup`, `update`, `rollback`, `run`, and `diff` in CI.

## [1.1.0] - 2026-12-08

### Added
- Compiled pure-Rust `velm` CLI workspace (`cli/velm-core` + `cli/velm`) implementing `status`, `context`, `theme`, `keys`, `version`, and `wt set-default` with zero C `-sys` dependencies.
- `velm status` one-screen workbench dashboard summarizing release/revision, active theme, dependency sync/backup safety state, and active workspace toolchain context.
- `velm theme check [name|path]` perceptual color linter validating WCAG contrast ratios, OKLCH hue separation, and appearance-aware ANSI pole invariants on built-in and `local-themes/*.json` manifests.
- `velm theme auto` OS light/dark appearance sync (Windows Registry, macOS `AppleInterfaceStyle`, Linux `gsettings`, plus `~/.config/velm/appearance.toml` preferences).
- Native Rust semantic `LS_COLORS` generator (`~/.config/velm/generated/ls-colors`) and TextMate `.tmTheme` generation (`~/.config/velm/generated/velm.tmTheme`) alongside full multi-surface atomic switching.
- Hybrid native-binary dispatch on Unix (`~/.local/libexec/velm/velm`) and Windows (`~/.local/bin/velm.exe`) with automatic script fallback and `VELM_BACKEND=script` escape hatch.
- Cached Rust CI parity checks (`context_resolver.py`, `theme_output.py`), downloadable Windows/Linux preview binaries, and 6-target native static GitHub Release builds (`linux-amd64`, `linux-arm64`, `windows-amd64`, `windows-arm64`, `darwin-arm64`, `darwin-amd64`).

## [1.0.1] - 2026-12-08

### Changed
- Recalibrated all four curated themes (`obsidian-slate`, `alabaster-slate`, `carbon-amber`, `nordic-ink`) with WCAG contrast, appearance-aware ANSI pole checks, and OKLCH hue-separation validation (resolving the `carbon-amber` accent/warning collision, lifting dark `ansi_0` above canvas background, fixing light-mode `ansi_0`/`ansi_15` poles in `alabaster-slate`, and differentiating `nordic-ink` into twilight indigo-violet).
- Decoupled static `ghostty` and `tmux` configs from generated theme includes under `~/.config/velm/generated/` so `velm update` and `velm rollback` no longer clobber active theme files, and added interactive live OSC 10/11/12/4 repaint on `velm theme <name>`.
- Upgraded `vivid` `LS_COLORS` palette from flat grey to restrained semantic tiers (directories, executables, symlinks, source, config, archives/media, muted, danger).
- Added optional `lazygit` and `yazi` package checks to Linux `apt` workstation installs for parity with `dnf`/`pacman`/`zypper`.
- Completed `te_ui_*` → `velm_ui_*` and `$terminalEnv*` → `$velm*` internal naming cleanup and removed pre-1.0 Deja and legacy path migration remnants.

### Fixed
- Removed duplicate `console_title_template` from `velm.omp.json` so shell hooks (`75-title.zsh` and `profile.ps1`) own dynamic OSC 0 / `RawUI.WindowTitle` tab titles without racing.
- Fixed prompt context manifest fingerprinting in Zsh and PowerShell to walk parent directories up to the Git worktree root rather than only inspecting `$PWD`.
- Eliminated the 5-second `#(whoami)` subprocess fork in `tmux` status-right in favor of zero-fork `#{E:USER}`.
- Fixed `velm_ui_load_theme` in `output.sh` to stay nounset-safe when `HOME` is unset.
- Fixed `render_theme_card.py` cursor alignment and regenerated `docs/media/themes.svg`.
- Normalized LF line endings across Unix configs, docs, and Python tests, and fixed the escaped tab in `.github/PULL_REQUEST_TEMPLATE.md`.

## [1.0.0] - 2026-12-08

### Added
- Rebranded CLI, paths, templates, and release artifacts to `velm`, with single-source branding, root `VERSION`, persisted `schema-version` (9), and `--tag` / `-Tag` release pinning in `bootstrap.sh` and `bootstrap.ps1`.
- 4 WCAG-checked dark and light themes (`obsidian-slate`, `alabaster-slate`, `carbon-amber`, `nordic-ink`) plus user-defined themes under `~/.config/velm/local-themes/*.json`, switching atomically across Oh My Posh, Windows Terminal (with blended `tabColor`), Ghostty (tmux-safe `SIGUSR2` live reload), tmux, Atuin, `vivid`, `fzf`, `eza`, `delta`, `lazygit`, `yazi`, `btop`, Zsh, and PowerShell.
- Dynamic OSC 0 / `RawUI.WindowTitle` tab titles (`<folder>`, `ssh · <host>`, `<cmd> · <folder>`) and working-directory sync (`OSC 9;9` on Windows Terminal, `OSC 7` on Zsh), plus a custom 128×128 `velm.png` Windows Terminal tab icon.
- Curated workstation TUI workbench (`lazygit`, `yazi` with cross-platform `yy` cd-on-exit wrapper, `btop`) and optional cached `mise` activation.
- Native `<Tab>` completion for `velm` on Zsh (`_velm`) and PowerShell (`Register-ArgumentCompleter`), built-in `velm keys` shortcut reference, and a one-time first-run welcome hint.
- Optional user-override hooks for Ghostty (`~/.config/velm/local.ghostty`) and tmux (`~/.config/velm/local.tmux.conf`) alongside `local.zsh` and `local.ps1`.
- Universal Linux package manager support (`apt-get`, `dnf`, `pacman`, `zypper`) with multi-distro container dry-run verification.
- Offline SHA-256 verification manifest support (`checksums.env`, `scripts/lock-checksums.sh`, `VELM_REQUIRE_CHECKSUM=1`).
- Threshold-gated `executiontime` (>2s) and zero-fork background job (`&N`) prompt indicators, plus outside-repo Python virtualenv and Conda detection in `velm context`.
- Reproducible VHS demo pipeline (`docs/media/*.tape`, `scripts/render-demos.sh`, `.github/workflows/demos.yml`), deterministic SVG theme showcase (`docs/media/themes.svg`), and release/checksum/PSScriptAnalyzer/live-integration CI workflows on GitHub Actions v7.

### Changed
- Zsh autosuggestions run history-first with async completion fallback; prompt context caching uses in-process manifest mtime fingerprinting with a 60s TTL; PowerShell caches Atuin, `zoxide`, and `mise` init scripts per binary metadata.
- Added full `fzf` + `fd` + `bat` + `eza` previews on `Ctrl+T`, `Alt+C`, and expanded `fzf-tab` completion targets.
- Polished Ghostty (Monaspace texture healing, `macos-option-as-alt`, balanced padding, hide mouse while typing) and tmux (`escape-time 50`, `tmux-256color`, Ghostty RGB, 1-based indexing, vi copy mode, automatic window renaming, path-preserving splits, fuzzy session popup).
- Themed PowerShell `$PSStyle.Formatting` roles to match the active palette and made test suites version- and theme-catalog-agnostic.

### Fixed
- Fixed Oh My Posh `console_title_template` referencing segment-only `.SSHSession` (which emitted empty `OSC 0` titles) and wired `global:Set-PoshContext` directly on PowerShell.
- Fixed PSReadLine `AddToHistoryHandler` invocation of `.NET` `Func<string, object>` delegates in VS Code integrated terminals.
- Fixed Zsh arithmetic glob evaluation on `sudo -i` in `_velm_command_title` and `$path` shadowing in `_velm_emit_osc7`.
- Prevented PowerShell warning exit codes from failing `velm update` / `velm rollback` verification, decoupled `tests/smoke.sh --source-only` from `python3`, and persisted `--no-font` / `-NoTerminalConfig` across `doctor`, `deps sync`, `update`, and `rollback`.
- Stopped locked Oh My Posh renderers in `uninstall.ps1`, replaced regex Windows Terminal `settings.json` patching with a JSONC-aware parser, enabled native Windows Arm64 binaries where published, tracked Debian/Ubuntu `bat`/`fd` compat symlinks, and cleaned ephemeral state on `--no-restore` uninstalls.
