#!/usr/bin/env python3
import os
from pathlib import Path
import platform
import shutil
import subprocess
import tempfile

if platform.system() != 'Linux':
    print('linux package managers: SKIP (non-Linux)')
    raise SystemExit(0)

ROOT = Path(__file__).resolve().parents[1]
BASH = shutil.which('bash')
if not BASH:
    raise SystemExit('linux package manager tests require bash')


def write_exe(path: Path, body: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text('#!/usr/bin/env bash\n' + body)
    path.chmod(0o755)


def make_base_bin(base: Path) -> Path:
    b = base / 'sysbin'
    b.mkdir(parents=True, exist_ok=True)
    for tool in ('bash', 'uname', 'dirname', 'env', 'mktemp', 'mkdir', 'rm', 'mv', 'cp', 'cat', 'awk', 'tr', 'head', 'grep', 'id', 'printf', 'chmod', 'ln', 'sleep', 'wc', 'du', 'tar', 'find', 'sort'):
        resolved = shutil.which(tool)
        if resolved and not (b / tool).exists():
            (b / tool).symlink_to(resolved)
    return b


def run_tools(pm_bin: Path, sys_bin: Path, home: Path, extra_env: dict[str, str]) -> subprocess.CompletedProcess[str]:
    env = {
        'HOME': str(home),
        'PATH': os.pathsep.join((str(pm_bin), str(sys_bin))),
        'TERM': 'dumb',
        'NO_COLOR': '1',
    }
    env.update(extra_env)
    return subprocess.run(
        [BASH, str(ROOT / 'scripts/install-tools-unix.sh')],
        env=env,
        text=True,
        capture_output=True,
    )


with tempfile.TemporaryDirectory(prefix='terminal-env-linux-pm-') as td:
    base = Path(td)
    sys_bin = make_base_bin(base)

    for pm_name, pm_bins, expect_cmd, expect_opt in (
        ('apt', ('apt-get', 'apt-cache'), 'apt-get install -y', 'fd-find'),
        ('dnf', ('dnf',), 'dnf install -y', 'lazygit'),
        ('pacman', ('pacman',), 'pacman -S --noconfirm --needed', 'vivid'),
        ('zypper', ('zypper',), 'zypper --non-interactive install -y', 'lazygit'),
    ):
        pm_bin = base / f'pm-{pm_name}'
        pm_bin.mkdir()
        log = base / f'{pm_name}.log'
        write_exe(pm_bin / 'sudo', 'exec "$@"\n')
        for bname in pm_bins:
            write_exe(
                pm_bin / bname,
                f'printf "%s %s\\n" "{bname}" "$*" >> "$PM_LOG"\n'
                'for arg in "$@"; do\n'
                '  if [[ $arg == ghostty ]]; then exit 1; fi\n'
                'done\n'
                'exit 0\n',
            )
        home = base / f'home-{pm_name}'
        home.mkdir()

        dry = run_tools(pm_bin, sys_bin, home, {'PROFILE': 'workstation', 'DRY_RUN': '1', 'PM_LOG': str(log)})
        assert dry.returncode == 0, f'{pm_name} dry-run failed: {dry.stderr}'
        assert expect_cmd in dry.stdout, f'{pm_name} dry-run missing {expect_cmd}: {dry.stdout}'
        assert expect_opt in dry.stdout, f'{pm_name} dry-run missing {expect_opt}: {dry.stdout}'
        assert not log.exists(), f'{pm_name} dry-run executed package manager'

        live = run_tools(pm_bin, sys_bin, home, {'PROFILE': 'minimal', 'DRY_RUN': '0', 'NO_FONT': '1', 'PM_LOG': str(log)})
        # Minimal profile still attempts chezmoi download unless already installed, so pre-seed fake chezmoi
        fake_chezmoi = home / '.local/bin/chezmoi'
        fake_chezmoi.parent.mkdir(parents=True, exist_ok=True)
        versions = dict(
            line.split('=', 1)
            for line in (ROOT / 'versions.env').read_text().splitlines()
            if '=' in line
        )
        write_exe(fake_chezmoi, f"printf 'chezmoi version v{versions['CHEZMOI_VERSION']}\\n'\n")
        log.unlink(missing_ok=True)
        live = run_tools(pm_bin, sys_bin, home, {'PROFILE': 'minimal', 'DRY_RUN': '0', 'NO_FONT': '1', 'PM_LOG': str(log)})
        assert live.returncode == 0, f'{pm_name} live minimal failed: {live.stderr}'
        logged = log.read_text()
        assert expect_cmd in logged and 'zsh' in logged, f'{pm_name} log missing install: {logged}'

        # bootstrap.sh accepts this PM in dry-run (when git is present and fails cleanly at clone or dry-run git missing)
        boot_env = {'HOME': str(home), 'PATH': os.pathsep.join((str(pm_bin), str(sys_bin))), 'TERM': 'dumb'}
        boot = subprocess.run([BASH, str(ROOT / 'bootstrap.sh'), '--dry-run'], env=boot_env, text=True, capture_output=True)
        assert boot.returncode == 1 and 'Git is not installed' in boot.stderr, f'{pm_name} bootstrap: {boot.stderr}'

    empty_bin = base / 'pm-none'
    empty_bin.mkdir()
    none_home = base / 'home-none'
    none_home.mkdir()
    unsupported = run_tools(empty_bin, sys_bin, none_home, {'PROFILE': 'server', 'DRY_RUN': '1'})
    assert unsupported.returncode != 0 and 'Unsupported Linux package manager' in unsupported.stderr

    boot_none = subprocess.run(
        [BASH, str(ROOT / 'bootstrap.sh'), '--dry-run'],
        env={'HOME': str(none_home), 'PATH': os.pathsep.join((str(empty_bin), str(sys_bin))), 'TERM': 'dumb'},
        text=True,
        capture_output=True,
    )
    assert boot_none.returncode == 1 and 'Unsupported Linux package manager' in boot_none.stderr

print('linux package managers: PASS')
