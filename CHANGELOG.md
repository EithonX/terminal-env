# Changelog

All notable changes to Terminal Environment are documented in this file.

## [Unreleased]

### Added
- 4 curated dark/light editorial themes (`obsidian-slate`, `alabaster-slate`, `carbon-amber`, `nordic-ink`) with atomic `terminal theme` switching across Ghostty, Windows Terminal, Oh My Posh, Atuin, vivid, tmux, lazygit, yazi, btop, Zsh, and PowerShell.
- Curated workstation TUI workbench (`lazygit`, `yazi` with cross-platform `yy` cd-on-exit wrapper, `btop`) and optional cached `mise` activation.
- Built-in `terminal keys` shortcut reference (`human`, `plain`, `json`).
- Universal Linux package manager support (`apt-get`, `dnf`, `pacman`, `zypper`) with multi-distro container verification.
- Offline SHA-256 verification manifest support (`checksums.env`, `scripts/lock-checksums.sh`, `TERMINAL_ENV_REQUIRE_CHECKSUM=1`).
- Threshold-gated `executiontime` (>2s) and zero-fork background jobs (`&N`) prompt indicators, plus outside-repo Python virtualenv and Conda detection in `terminal context`.
- Release, checksum refresh, PSScriptAnalyzer, multi-distro container, and live end-to-end integration CI workflows.

### Changed
- Zsh autosuggestions now run history-first with async completion fallback for zero-lag typing.
- Prompt context caching uses in-process manifest mtime fingerprinting with a 60s fallback TTL; PowerShell caches Atuin, zoxide, and mise init scripts per binary metadata.
- Full `fzf` + `fd` + `bat` + `eza` previews on `Ctrl+T`, `Alt+C`, and expanded `fzf-tab` completion targets.
- Polished Ghostty (Monaspace texture healing, `macos-option-as-alt`, dark/light chrome) and tmux (`escape-time 50`, `tmux-256color`, Ghostty RGB, 1-based indexing, vi copy mode, path-preserving splits, fuzzy session popup).

### Fixed
- Prevented PowerShell warning exit codes from failing `terminal update` and `terminal rollback` verification gates.
- Decoupled `tests/smoke.sh --source-only` from `python3` for minimal server updates.
- Persisted `--no-font` and `-NoTerminalConfig` flags across `verify`, `doctor`, `deps sync`, `update`, and `rollback`.
- Stopped locked Oh My Posh renderers in `uninstall.ps1`, replaced regex Windows Terminal `settings.json` patching with a JSONC-aware parser, and enabled native Windows Arm64 binaries where published.
- Hardened ANSI CSI stripping in `output.sh`, tracked Debian/Ubuntu `bat`/`fd` compat symlinks, and cleaned ephemeral state on `--no-restore` uninstalls.
