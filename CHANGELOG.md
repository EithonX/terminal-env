# Changelog

All notable changes to velm are documented in this file.

## [Unreleased]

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
