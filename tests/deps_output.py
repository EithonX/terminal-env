#!/usr/bin/env python3
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
RUST_BIN = os.environ.get('VELM_RUST_BIN', '').strip()
DEPS = ROOT / 'dot_local/bin/executable_velm-deps'
BASH = shutil.which('bash')
if not BASH:
    raise SystemExit('dependency output tests require bash')


def write_exe(path: Path, body: str) -> None:
    path.write_text('#!/usr/bin/env bash\n' + body)
    path.chmod(0o755)


def run_deps(home: Path, fakebin: Path, *args: str, extra_env: dict[str, str] | None = None) -> subprocess.CompletedProcess[str]:
    env = os.environ.copy()
    env.update({
        'HOME': str(home),
        'XDG_CONFIG_HOME': str(home / '.config'),
        'XDG_CACHE_HOME': str(home / '.cache'),
        'XDG_DATA_HOME': str(home / '.local/share'),
        'XDG_STATE_HOME': str(home / '.local/state'),
        'PATH': str(fakebin) + os.pathsep + env['PATH'],
        'TERM': 'xterm-256color',
        'COLUMNS': '80',
    })
    env.pop('NO_COLOR', None)
    if extra_env:
        env.update(extra_env)
    if not RUST_BIN:
        env['VELM_BACKEND'] = 'script'
    cmd = [RUST_BIN, 'deps', *args] if RUST_BIN else [BASH, str(DEPS), *args]
    return subprocess.run(cmd, env=env, text=True, capture_output=True)


with tempfile.TemporaryDirectory(prefix='velm-deps-') as td:
    base = Path(td)
    home = base / 'home'
    fakebin = base / 'bin'
    fakebin.mkdir(parents=True)
    source = home / '.local/share/velm/source'
    state = home / '.local/state/velm'
    source.mkdir(parents=True)
    state.mkdir(parents=True)
    shutil.copy2(ROOT / 'versions.env', source / 'versions.env')
    (state / 'profile').write_text('server\n')

    ver_env = dict(line.split('=', 1) for line in (ROOT / 'versions.env').read_text().splitlines() if '=' in line and not line.lstrip().startswith('#'))
    fzf_ver = ver_env['FZF_VERSION']
    versions = {
        'oh-my-posh': ver_env['OH_MY_POSH_VERSION'],
        'atuin': ver_env['ATUIN_VERSION'],
        'fzf': fzf_ver,
        'zoxide': ver_env['ZOXIDE_VERSION'],
        'chezmoi': ver_env['CHEZMOI_VERSION'],
    }
    for name, version in versions.items():
        write_exe(fakebin / name, f"if [[ ${{1:-}} == --version ]]; then printf '%s\\n' '{version}'; fi\nexit 0\n")

    velm_bin_ver = ver_env.get('VELM_BIN_VERSION', '').strip()
    expected_count = 9
    if velm_bin_ver:
        expected_count = 10
        fake_velm_bin = home / '.local/libexec/velm/velm'
        fake_velm_bin.parent.mkdir(parents=True, exist_ok=True)
        write_exe(fake_velm_bin, f"if [[ ${{1:-}} == --version ]]; then printf 'velm %s (static)\\n' '{velm_bin_ver}'; fi\nexit 0\n")

    auto_sha = ver_env['ZSH_AUTOSUGGESTIONS_SHA'].ljust(40, 'a')
    comp_sha = ver_env['ZSH_COMPLETIONS_SHA'].ljust(40, 'a')
    ft_sha = ver_env['FZF_TAB_SHA'].ljust(40, 'a')
    hl_sha = ver_env.get('ZSH_SYNTAX_HIGHLIGHTING_SHA', '').ljust(40, 'a')
    hl_ref = ver_env['ZSH_SYNTAX_HIGHLIGHTING_REF']

    git_body = (
        'if [[ ${1:-} == -C ]]; then\n'
        '  path=$2; shift 2\n'
        '  name=${path##*/}\n'
        '  if [[ ${1:-} == rev-parse && ${2:-} == HEAD ]]; then\n'
        '    case "$name" in\n'
        f"      zsh-autosuggestions) printf '{auto_sha}\\n' ;;\n"
        f"      zsh-completions) printf '{comp_sha}\\n' ;;\n"
        f"      fzf-tab) printf '{ft_sha}\\n' ;;\n"
        f"      zsh-syntax-highlighting) printf '{hl_sha}\\n' ;;\n"
        '      *) exit 1 ;;\n'
        '    esac\n'
        '    exit 0\n'
        '  fi\n'
        '  if [[ ${1:-} == describe && ${2:-} == --tags && ${3:-} == --exact-match ]]; then\n'
        '    [[ $name == zsh-syntax-highlighting ]] || exit 1\n'
        f"    printf '{hl_ref}\\n'\n"
        '    exit 0\n'
        '  fi\n'
        'fi\n'
        'exit 1\n'
    )
    write_exe(fakebin / 'git', git_body)

    healthy = run_deps(home, fakebin, 'status', '--color=never')
    assert healthy.returncode == 0, healthy.stderr
    assert 'velm · dependencies' in healthy.stdout
    assert f'Up to date · {expected_count} dependencies' in healthy.stdout
    assert 'OK' not in healthy.stdout and 'MISMATCH' not in healthy.stdout

    verbose = run_deps(home, fakebin, 'status', '--verbose', '--color=never')
    assert verbose.returncode == 0, verbose.stderr
    assert '\nTools\n' in verbose.stdout and '\nPlugins\n' in verbose.stdout
    assert 'Oh My Posh' in verbose.stdout and 'zsh-autosuggestions' in verbose.stdout

    plain = run_deps(home, fakebin, 'status', '--format=plain', '--color=always')
    assert plain.returncode == 0, plain.stderr
    assert plain.stdout.startswith('meta\tprofile\tserver\n')
    assert f'dependency\tmatch\tfzf\tTools\tfzf\t{fzf_ver}\t{fzf_ver}\t' in plain.stdout
    assert '\x1b[' not in plain.stdout

    structured = run_deps(home, fakebin, 'status', '--format', 'json')
    assert structured.returncode == 0, structured.stderr
    payload = json.loads(structured.stdout)
    assert payload['command'] == 'dependencies' and payload['action'] == 'status'
    assert payload['summary'] == {'dependencies': expected_count, 'mismatch': 0, 'pending': False}
    assert len(payload['dependencies']) == expected_count

    write_exe(fakebin / 'fzf', "if [[ ${1:-} == --version ]]; then printf '0.73.0\\n'; fi\nexit 0\n")
    mismatch = run_deps(home, fakebin, 'status', '--color=never')
    assert mismatch.returncode == 1
    assert 'Attention' in mismatch.stdout
    assert f'warning · installed 0.73.0 · pinned {fzf_ver}' in mismatch.stdout
    assert 'MISMATCH' not in mismatch.stdout

    colored = run_deps(home, fakebin, 'status', '--color=always')
    assert colored.returncode == 1 and '\x1b[' in colored.stdout
    no_color = run_deps(home, fakebin, 'status', extra_env={'NO_COLOR': '1'})
    assert no_color.returncode == 1 and '\x1b[' not in no_color.stdout

    (state / 'deps-pending').write_text('fixture\n')
    pending = run_deps(home, fakebin, 'status', '--format=json')
    pending_payload = json.loads(pending.stdout)
    assert pending.returncode == 1
    assert pending_payload['summary']['pending'] is True
    (state / 'deps-pending').unlink()

    quiet = run_deps(home, fakebin, 'status', '--quiet')
    assert quiet.returncode == 1 and quiet.stdout == ''

    (state / 'profile').write_text('minimal\n')
    minimal = run_deps(home, fakebin, 'status', '--color=never')
    assert minimal.returncode == 0
    assert 'Minimal profile · optional managed dependencies are intentionally omitted' in minimal.stdout
    (state / 'profile').write_text('server\n')

    write_exe(fakebin / 'fzf', f"if [[ ${{1:-}} == --version ]]; then printf '{fzf_ver}\\n'; fi\nexit 0\n")
    (state / 'profile').write_text('workstation\n')
    (state / 'no-font').write_text('1\n')
    nofont_status = run_deps(home, fakebin, 'status', '--format=json')
    assert nofont_status.returncode == 0, nofont_status.stderr
    nofont_payload = json.loads(nofont_status.stdout)
    assert all(d['id'] != 'nerd_fonts' for d in nofont_payload['dependencies'])

    scripts = source / 'scripts'
    scripts.mkdir()
    (scripts / 'install-tools-unix.sh').write_text("#!/usr/bin/env bash\nprintf 'tool progress NO_FONT=%s\\n' \"${NO_FONT:-unset}\"\n")
    (scripts / 'build-zsh-plugins.sh').write_text("#!/usr/bin/env bash\nprintf 'plugin progress\\n'\n")
    nofont_sync = run_deps(home, fakebin, 'sync', '--dry-run', '--format=json')
    assert nofont_sync.returncode == 0, nofont_sync.stderr
    assert 'NO_FONT=1' in nofont_sync.stderr

    (state / 'no-font').unlink()
    (state / 'profile').write_text('server\n')
    sync = run_deps(home, fakebin, 'sync', '--dry-run', '--format=json')
    assert sync.returncode == 0, sync.stderr
    sync_payload = json.loads(sync.stdout)
    assert sync_payload == {
        'command': 'dependencies', 'action': 'sync', 'profile': 'server',
        'dry_run': True, 'status': 'dry-run'
    }
    assert 'tool progress' in sync.stderr and 'plugin progress' in sync.stderr
    assert 'progress' not in sync.stdout

    invalid = run_deps(home, fakebin, 'status', '--dry-run')
    assert invalid.returncode == 2
    assert '--dry-run is only valid with sync.' in invalid.stderr

print('dependency output: PASS')
