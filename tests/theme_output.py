#!/usr/bin/env python3
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
RUST_BIN = os.environ.get('VELM_RUST_BIN', '').strip()
THEME = ROOT / 'dot_local/bin/executable_velm-theme'
BASH = shutil.which('bash')
if not RUST_BIN and not BASH:
    raise SystemExit('theme output tests require bash or VELM_RUST_BIN')


def run_theme(home: Path, *args: str, extra_env: dict[str, str] | None = None) -> subprocess.CompletedProcess[str]:
    env = os.environ.copy()
    env.update({
        'HOME': str(home),
        'XDG_CONFIG_HOME': str(home / '.config'),
        'XDG_CACHE_HOME': str(home / '.cache'),
        'XDG_DATA_HOME': str(home / '.local/share'),
        'XDG_STATE_HOME': str(home / '.local/state'),
        'TERM': 'xterm-256color',
        'COLUMNS': '80',
        'VELM_GHOSTTY_LIVE_RELOAD': '0',
    })
    env.pop('NO_COLOR', None)
    if extra_env:
        env.update(extra_env)
    cmd = [RUST_BIN, 'theme', *args] if RUST_BIN else [BASH, str(THEME), *args]
    return subprocess.run(cmd, env=env, text=True, capture_output=True)


catalog_names = sorted(p.stem for p in (ROOT / 'dot_config/velm/themes').glob('*.json'))
assert 'obsidian-slate' in catalog_names and 'alabaster-slate' in catalog_names
light_data = json.loads((ROOT / 'dot_config/velm/themes/alabaster-slate.json').read_text(encoding='utf-8'))

with tempfile.TemporaryDirectory(prefix='velm-theme-') as td:
    base = Path(td)
    home = base / 'home'
    cfg = home / '.config'
    shutil.copytree(ROOT / 'dot_config/velm/themes', cfg / 'velm/themes')
    (cfg / 'oh-my-posh').mkdir(parents=True)
    shutil.copy2(ROOT / 'dot_config/oh-my-posh/velm.omp.json', cfg / 'oh-my-posh/velm.omp.json')
    (cfg / 'atuin/themes').mkdir(parents=True)
    (cfg / 'vivid/themes').mkdir(parents=True)
    (cfg / 'ghostty').mkdir(parents=True)
    (cfg / 'tmux').mkdir(parents=True)
    (cfg / 'lazygit').mkdir(parents=True)
    (cfg / 'yazi').mkdir(parents=True)
    (cfg / 'btop/themes').mkdir(parents=True)
    shutil.copy2(ROOT / 'dot_config/ghostty/config.tmpl', cfg / 'ghostty/config')
    shutil.copy2(ROOT / 'dot_config/tmux/tmux.conf', cfg / 'tmux/tmux.conf')
    ghostty_before = (cfg / 'ghostty/config').read_bytes()
    tmux_before = (cfg / 'tmux/tmux.conf').read_bytes()

    listed = run_theme(home, 'list', '--format=json', '--color=always')
    assert listed.returncode == 0, listed.stderr
    assert '\x1b[' not in listed.stdout and '\x1b]' not in listed.stdout
    list_payload = json.loads(listed.stdout)
    assert list_payload['command'] == 'theme' and list_payload['action'] == 'list'
    assert list_payload['active'] == 'obsidian-slate'
    assert [t['name'] for t in list_payload['themes']] == catalog_names

    status = run_theme(home, '--format=json')
    assert status.returncode == 0, status.stderr
    assert json.loads(status.stdout)['theme'] == 'obsidian-slate'

    applied = run_theme(home, 'alabaster-slate', '--format=json', '--color=always')
    assert applied.returncode == 0, applied.stderr
    assert '\x1b[' not in applied.stdout and '\x1b]' not in applied.stdout
    app_payload = json.loads(applied.stdout)
    assert app_payload['status'] == 'applied'
    assert app_payload['theme'] == 'alabaster-slate'
    assert app_payload['appearance'] == 'light'
    assert set(app_payload['surfaces']) >= {'theme.json', 'oh-my-posh', 'zsh', 'atuin', 'vivid', 'ghostty', 'tmux', 'lazygit', 'yazi', 'btop'}

    assert (home / '.local/state/velm/theme').read_text().strip() == 'alabaster-slate'
    tokens = json.loads((cfg / 'velm/theme.json').read_text())
    assert tokens['bg'] == light_data['bg'] and tokens['accent'] == light_data['accent']

    omp = json.loads((cfg / 'oh-my-posh/velm.omp.json').read_text())
    assert omp['palette']['accent'] == light_data['accent'] and omp['palette']['bg'] == light_data['bg']

    theme_zsh = (cfg / 'velm/generated/theme.zsh').read_text()
    assert "VELM_THEME='alabaster-slate'" in theme_zsh and '--light' in theme_zsh

    assert f'AlertInfo = "{light_data["accent"]}"' in (cfg / 'atuin/themes/velm.toml').read_text()
    vivid_out = (cfg / 'vivid/themes/velm.yml').read_text()
    assert f"accent: '{light_data['accent'].lstrip('#').lower()}'" in vivid_out
    assert f"purple: '{light_data['ansi_5'].lstrip('#').lower()}'" in vivid_out

    assert (cfg / 'ghostty/config').read_bytes() == ghostty_before
    assert (cfg / 'tmux/tmux.conf').read_bytes() == tmux_before
    ghostty_theme = (cfg / 'velm/generated/ghostty.theme').read_text()
    assert f"background = {light_data['bg'].lower()}" in ghostty_theme
    assert 'window-theme = light' in ghostty_theme
    assert f"palette = 15={light_data['ansi_15'].lower()}" in ghostty_theme
    tmux_theme = (cfg / 'velm/generated/tmux.theme').read_text()
    assert f"bg={light_data['bg'].lower()},fg={light_data['muted'].lower()}" in tmux_theme
    assert '#(whoami)' not in tmux_theme and '#{E:USER}' in tmux_theme

    assert f'"{light_data["accent"]}"' in (cfg / 'lazygit/config.yml').read_text()
    assert f'fg = "{light_data["accent"]}"' in (cfg / 'yazi/theme.toml').read_text()
    assert f'theme[main_bg]="{light_data["bg"]}"' in (cfg / 'btop/themes/velm.theme').read_text()

    if RUST_BIN:
        # Native Rust engine also generates LS_COLORS + .tmTheme + supports check and auto.
        ls_colors = (cfg / 'velm/generated/ls-colors').read_text()
        assert 'di=1;38;2;' in ls_colors and '*.rs=38;2;' in ls_colors
        tmtheme = (cfg / 'velm/generated/velm.tmTheme').read_text()
        assert '<plist version="1.0">' in tmtheme and light_data['accent'] in tmtheme

        checked = run_theme(home, 'check', '--format=json')
        assert checked.returncode == 0, checked.stderr + checked.stdout
        chk_payload = json.loads(checked.stdout)
        assert chk_payload['ok'] is True and len(chk_payload['themes']) == len(catalog_names)

        auto_dark = run_theme(home, 'auto', '--format=json', extra_env={'VELM_OS_APPEARANCE': 'dark'})
        assert auto_dark.returncode == 0, auto_dark.stderr
        assert json.loads(auto_dark.stdout)['theme'] == 'obsidian-slate'
        auto_light = run_theme(home, 'auto', '--format=json', extra_env={'VELM_OS_APPEARANCE': 'light'})
        assert auto_light.returncode == 0, auto_light.stderr
        assert json.loads(auto_light.stdout)['theme'] == 'alabaster-slate'

    local_dir = cfg / 'velm/local-themes'
    local_dir.mkdir(parents=True)
    custom = dict(light_data, name='studio-moss', label='Studio Moss', appearance='dark', description='User theme', bg='#101614', accent='#7FD4B0')
    (local_dir / 'studio-moss.json').write_text(json.dumps(custom, indent=2) + '\n')
    custom_list = json.loads(run_theme(home, 'list', '--format=json').stdout)
    assert any(t['name'] == 'studio-moss' for t in custom_list['themes'])
    custom_set = run_theme(home, 'studio-moss', '--format=json')
    assert custom_set.returncode == 0, custom_set.stderr
    assert json.loads((cfg / 'oh-my-posh/velm.omp.json').read_text())['palette']['accent'] == '#7FD4B0'

    plain_set = run_theme(home, 'set', 'carbon-amber', '--format=plain')
    assert plain_set.returncode == 0 and plain_set.stdout == 'theme\tapplied\tcarbon-amber\tCarbon Amber\tdark\n'

    quiet_set = run_theme(home, 'nordic-ink', '--quiet')
    assert quiet_set.returncode == 0 and quiet_set.stdout == ''
    assert (home / '.local/state/velm/theme').read_text().strip() == 'nordic-ink'

    bad = run_theme(home, 'does-not-exist')
    assert bad.returncode == 2 and 'Unknown theme' in bad.stderr
    bad_name = run_theme(home, '../etc/passwd')
    assert bad_name.returncode == 2 and 'Invalid theme name' in bad_name.stderr

print('theme output: PASS')
