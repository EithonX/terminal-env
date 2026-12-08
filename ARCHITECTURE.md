# Architecture

velm keeps shell behavior, package installation, and updates separate on purpose.

## Rules

1. **Native shells win.** PowerShell 7 on Windows; Zsh on macOS/Linux.
2. **Core commands are not replaced.** Rich alternatives are explicit (`ll`, `lt`, `bat`, `rg`, etc.).
3. **Interactive extras fail open.** A broken Atuin/fzf/prompt integration must still leave a usable shell.
4. **No network work during shell startup.** Installation and updates are explicit actions.
5. **The repo is the configuration source; `versions.env` is the dependency contract.**
6. **Machine-local secrets and history never belong in Git.**

## Native Rust core

The `cli/` Cargo workspace splits into three crates: `velm-core` (pure-Rust command logic, zero C `-sys` dependencies, zero async runtime), `velm-tui` (`ratatui` interactive palette and live Theme Studio), and `velm` (thin `lexopt` binary). On Unix the native binary installs to `~/.local/libexec/velm/velm`; on Windows it installs to `~/.local/bin/velm.exe` using atomic rename-aside upgrades. Existing shell implementations remain as automatic fallbacks when the native binary is absent or `VELM_BACKEND=script` is set.

Parent-shell mutations (`cd`, `reload-theme`, `title`) flow through a strictly bounded `VELM_DIRECTIVE_FILE` protocol evaluated only on exit `0` by the thin `velm()` shell wrapper in Zsh and PowerShell—never via `eval`. Static tool configurations (`ghostty`, `tmux`) remain managed by `chezmoi` while dynamic palette outputs live under `~/.config/velm/generated/`, preventing `velm update` and `velm rollback` from clobbering active themes.

## Ownership

- `bootstrap.sh` / `bootstrap.ps1` — minimal network bootstrap: obtain Git if necessary, clone an updateable branch, and delegate.
- `install.sh` / `install.ps1` — authoritative install/migration path, backups, system prerequisites, and transactional recovery.
- `chezmoi` — renders managed configuration.
- `velm` — preferred maintenance dispatcher; delegates to the command implementations below.
- `velm update` / `velm-update` — fast-forward Git source + validate + apply configuration.
- `velm deps` / `velm-deps` — reconcile external tools/plugins to `versions.env`.
- `velm rollback` / `velm-rollback` — return to the previous applied Git revision.
- `velm doctor` / `velm-doctor` — diagnose the installed environment.
- `velm context` / `velm-context` — resolve repository-bounded project toolchain context and provenance.
- `velm theme` / `velm-theme` — inspect and atomically switch curated dark/light palettes across managed terminal surfaces.

## Bootstrap boundary

The one-command bootstrap is intentionally small. It does not render configuration, install pinned portable tools itself, or maintain separate state. It obtains only the prerequisite needed to fetch the repository, clones an updateable branch into a temporary directory, and invokes the normal installer. The installer copies that Git metadata into the managed source, so later updates use the same `origin` and branch through `velm update`.

A failed bootstrap removes its temporary checkout. Once the main installer begins, its normal transaction/rollback rules apply.

The full installer is staged as `Preflight → Plan → Apply → Verify → Finish`. Preflight rejects local source collisions and unsupported platform prerequisites before provisioning begins. Apply remains transactional. Verify runs the installed doctor with the managed tool directory active on `PATH`; non-minimal profiles also require the pinned dependency status to be synchronized. Only after verification succeeds is the transaction marked complete and eligible for normal retention pruning. A verification failure remains inside the active transaction and restores the previous managed state.

## Project context

Prompt runtime metadata comes from velm's resolver rather than generic language-file detection. The resolver walks from the current directory to the Git worktree root and no farther. Outside a repository it inspects only the current directory.

For Node, Python, Go, and Rust, selectors, compatibility constraints, and the active executable are separate facts. Every reported selector or constraint retains its source path. Same-family declarations use the nearest source; incompatible strong selectors from different supported sources become an explicit conflict. Active runtime checks run only when project metadata makes that toolchain relevant. Selector and constraint compatibility are evaluated only for syntax the resolver understands; unsupported selection or range syntax is reported as unknown rather than guessed.

Prompt evaluation is local-only. Runtime probes disable mise network and auto-install behavior; Go probing also forces the local toolchain and Rust probing disables rustup auto-install. Shell integrations cache prompt context using change-driven manifest fingerprinting (directory, environment, and local manifest mtimes) with a 60-second fallback TTL so repeated prompts avoid unnecessary forks; `velm context` always performs a fresh diagnostic resolution and can emit plain or JSON data for inspection.

## Maintenance output

Maintenance commands share small platform-native renderers rather than embedding independent color and spacing rules in each command. Unix commands use `.local/lib/velm/output.sh`; PowerShell commands use `.config/velm/powershell/output.ps1`. Both implement the same semantic roles, narrow-terminal row behavior, control-character sanitization, and color policy.

The preferred maintenance surface is the thin `velm` dispatcher. It delegates to the existing command implementations rather than reimplementing their state machines: `velm doctor`, `velm update`, `velm deps`, `velm context`, `velm backup`, and `velm rollback`. Legacy `velm-*` entry points remain installed as compatibility shims. `velm deps check` aliases dependency status, and `velm version` reports installed source identity instead of claiming an independent semantic version that the project does not currently publish.

Doctor established the reference grammar. Dependencies, update, backup, rollback, and the full installer use the same semantic roles and output contracts where their data model warrants them. Human output is optimized for exceptions and no-op states, plain output is stable line-oriented data, and JSON contains the complete machine-readable result. Project-context plain output uses tab-separated record types so provenance remains scriptable without parsing the human layout. In automatic color mode, redirected output, `NO_COLOR`, and `TERM=dumb` disable ANSI styling. Expected command results stay on stdout; update/apply/install progress, diagnostics, and option/usage failures use stderr. `velm backup` deliberately retains the historical backup contract of printing only the archive path unless an explicit format is requested.

Source updates and rollbacks are fail-closed around managed Git state. `velm update` accepts only a fast-forward from the active revision, validates the incoming source before accepting it, and restores the prior source/configuration on an apply failure. `velm rollback` validates the recorded commit, refuses dirty source state, requires confirmation (or `--yes` for automation), and restores the previously active revision/configuration if the target cannot be validated or applied. Dependency pin changes never trigger hidden package work; they set `deps-pending` for an explicit `velm deps sync`.

## Interaction model

PowerShell reuses an already loaded PSReadLine module. Optional integrations must return successful, nonempty initialization output before it is evaluated. Oh My Posh owns per-shell session state and always initializes through its own supported entry point. Zsh records successful completion audits even when compinit leaves the dump unchanged, and GPG agent notification runs detached from the startup path.

On Zsh, inline suggestions prioritize instant in-memory history recall and fall back to the native completion engine only when history has no hit (and never on multiline or pasted buffers). Tab remains explicit completion through fzf-tab with restrained file/directory/Git/process previews; Ctrl+R belongs to Atuin. On Windows, PSReadLine owns inline prediction, Atuin and zoxide init scripts are cached per binary fingerprint under `~/.cache/velm/pwsh/`, and Atuin owns deep history search.

Windows Terminal receives an additive fragment rather than a replacement settings file. The custom profile launches `pwsh.exe`, and the redundant auto-generated PowerShell 7 profiles are hidden through fragment updates while the legacy Windows PowerShell profile is left available for compatibility.

## Storage

The original pre-install restore point is retained until uninstall. Uninstall validates that restore point before mutation, shows the destructive plan, and restores it by default; removing managed files without restoration requires the explicit `--no-restore` override. On Windows the restore point also carries the previous PowerShell profile hook, Windows Terminal state, and managed-font registry provenance. The newest three successful automatic transaction snapshots are retained. Manual backups are never auto-pruned. Temporary release/font archives are deleted after provisioning.

Workstation font installation keeps only Regular, Bold, Italic, and Bold Italic Monaspice Neon Nerd Font faces. Server profiles install no fonts because the SSH client renders them.
