# Security

## Commands and history

Atuin's secret filter is enabled and additional credential-shaped patterns are excluded. Zsh history honors leading-space exclusion. No heuristic catches every secret: prefer stdin, environment files with proper permissions, or a secret manager over putting credentials directly in command arguments.

`velm context --format json` and `--format plain` include authoritative provenance such as local source and executable paths. Review machine output before posting it publicly if local usernames, project paths, or host-specific details are sensitive.

## Workspace layouts and task execution

Repository-local `.velm.toml` workspace layouts are fail-closed by default. Commands declared in `[[layout]]` never execute until explicitly approved via `velm ws trust`, which displays every layout command, prompts for confirmation (or requires `--yes`), and records the file's SHA-256 digest in `~/.local/state/velm/trusted-workspaces.json`. Any edit to `.velm.toml` invalidates trust immediately.

`velm run` executes discovered project tasks directly via `argv` (`Command::new`) without invoking a shell (`sh -c` or `pwsh -Command`), eliminating shell-metacharacter injection from untrusted repository manifests.

## Remote SSH sync

`velm ssh sync` pushes only an explicit non-secret allowlist (`local.zsh`, `local.tmux.conf`, `appearance.toml`, and `local-themes/*.json`) plus the active theme name. SSH keys, tokens, `.env` files, Windows profiles, and history databases are never synced. Pre-existing remote override files are backed up under `~/.local/state/velm/backups/ssh-sync-<utc>/` before atomic replacement. Syncing to a host classified as `prod` requires interactive confirmation or `--yes`. When `--bootstrap --tag <tag>` is used, both the bootstrap script URL and repository ref are pinned to `<tag>`.

## Downloads

Pinned portable tools and native `velm` binaries come from deterministic upstream GitHub release URLs over TLS. Versions are pinned in `versions.env`, and offline SHA-256 digests can be locked in `checksums.env` (via `scripts/lock-checksums.sh` or `.github/workflows/checksums.yml`). When `checksums.env` contains an asset's digest, verification runs locally without hitting the GitHub API. Set `VELM_REQUIRE_CHECKSUM=1` to fail closed if no SHA-256 digest is available. Zsh plugins are pinned to release refs and commit SHAs in `versions.env`.

## Network bootstrap

The convenience install commands execute `bootstrap.ps1` or `bootstrap.sh` from this repository over HTTPS. The bootstrap is deliberately small: it acquires Git when necessary, clones the requested branch or tag (`--tag` / `-Tag` / `VELM_TAG`), and delegates to the transactional installer without permanently lowering PowerShell execution policy.

Executing a mutable branch bootstrap means trusting the current repository contents. `VELM_REPO` intentionally permits a fork or mirror and transfers the same trust to that repository. Users who need review-before-execution should pin a release tag or clone and inspect the repository before running the installer.

## Paste behavior

The setup relies on bracketed paste and does not intentionally execute pasted blocks automatically. Ghostty paste protection is enabled; Windows Terminal keeps its built-in paste warnings. Review generated commands before running them.

## Recovery and data preservation

Installations snapshot managed files before replacement and do not complete the transaction until doctor and pinned-dependency checks pass. Configuration writes in the native `velm` binary use exclusive temporary files (`create_new`), `sync_all`, and backup-aside replacement on Windows so a failed write cannot delete an existing file.

`velm update` checks static managed files for local edits (`velm diff`) and fails closed before overwriting unless `--force` is passed. Both `install` rollback and `uninstall` remove only managed entries inside `~/.config/velm/`—preserving user-owned overrides (`local.zsh`, `local.ps1`, `local.ghostty`, `local.tmux.conf`, `local-themes/`, `workspaces.toml`, `hosts.toml`), manual backups, system packages, and history databases.

## Reporting issues

Do not include tokens, shell history, private SSH configuration, credentials, or private hostnames in public issues. For a security vulnerability, use GitHub's private vulnerability reporting feature if it is enabled for the repository.
