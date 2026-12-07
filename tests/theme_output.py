#!/usr/bin/env python3
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
THEME = ROOT / 'dot_local/bin/executable_terminal-theme'
BASH = shutil.which('bash')
if not BASH:
    raise SystemExit('theme output tests require bash')


def run_theme(home: Path, *args: str, extra_env: dict[str, str] | None = None) -> subprocess.CompletedProcess[str]:
    env = os.environ.copy()
    env.update({
        'HOME': str(home),
        'XDG_CONFIG_HOME': str(home / '.config'),
        'XDG_CACHE_HOME': str(home / '.cache'),
        'TERM': 'xterm-256color',
        'COLUMNS': '80',
    })
    env.pop('NO_COLOR', None)
    if extra_env:
        env.update(extra_env)
    return subprocess.run([BASH, str(THEME), *args], env=env, text=True, capture_output=True)


with tempfile.TemporaryDirectory(prefix='terminal-env-theme-') as td:
    base = Path(td)
    home = base / 'home'
    cfg = home / '.config'
    shutil.copytree(ROOT / 'dot_config/terminal-env/themes', cfg / 'terminal-env/themes')
    (cfg / 'atuin/themes').mkdir(parents=True)
    (cfg / 'vivid/themes').mkdir(parents=True)
    (cfg / 'ghostty').mkdir(parents=True)
    (cfg / 'tmux').mkdir(parents=True)
    (cfg / 'lazygit').mkdir(parents=True)
    (cfg / 'yazi').mkdir(parents=True)
    (cfg / 'btop/themes').mkdir(parents=True)
    shutil.copy2(ROOT / 'dot_config/ghostty/config.tmpl', cfg / 'ghostty/config')
    shutil.copy2(ROOT / 'dot_config/tmux/tmux.conf', cfg / 'tmux/tmux.conf')

    listed = run_theme(home, 'list', '--format=json', '--color=always')
    assert listed.returncode == 0, listed.stderr
    assert '\x1b[' not in listed.stdout
    list_payload = json.loads(listed.stdout)
    assert list_payload['command'] == 'theme' and list_payload['action'] == 'list'
    assert list_payload['active'] == 'obsidian-slate'
    names = [t['name'] for t in list_payload['themes']]
    assert names == ['alabaster-slate', 'carbon-amber', 'nordic-ink', 'obsidian-slate'], names

    status = run_theme(home, '--format=json')
    assert status.returncode == 0, status.stderr
    assert json.loads(status.stdout)['theme'] == 'obsidian-slate'

    applied = run_theme(home, 'alabaster-slate', '--format=json', '--color=always')
    assert applied.returncode == 0, applied.stderr
    assert '\x1b[' not in applied.stdout
    app_payload = json.loads(applied.stdout)
    assert app_payload['status'] == 'applied'
    assert app_payload['theme'] == 'alabaster-slate'
    assert app_payload['appearance'] == 'light'
    assert set(app_payload['surfaces']) >= {'theme.json', 'zsh', 'atuin', 'vivid', 'ghostty', 'tmux', 'lazygit', 'yazi', 'btop'}

    assert (home / '.local/state/terminal-env/theme').read_text().strip() == 'alabaster-slate'
    tokens = json.loads((cfg / 'terminal-env/theme.json').read_text())
    assert tokens['bg'] == '#F6F8FA' and tokens['accent'] == '#1A6FA0'

    theme_zsh = (cfg / 'terminal-env/theme.zsh').read_text()
    assert "TERMINAL_ENV_THEME='alabaster-slate'" in theme_zsh
    assert '--light' in theme_zsh

    atuin_toml = (cfg / 'atuin/themes/terminal-env.toml').read_text()
    assert 'AlertInfo = "#1A6FA0"' in atuin_toml

    vivid_yml = (cfg / 'vivid/themes/terminal-env.yml').read_text()
    assert "accent: '1a6fa0'" in vivid_yml

    ghostty_cfg = (cfg / 'ghostty/config').read_text()
    assert 'background = #f6f8fa' in ghostty_cfg
    assert 'window-theme = light' in ghostty_cfg
    assert 'macos-option-as-alt = true' in ghostty_cfg

    tmux_cfg = (cfg / 'tmux/tmux.conf').read_text()
    assert 'bg=#f6f8fa,fg=#6e7d8c' in tmux_cfg
    assert 'base-index 1' in tmux_cfg

    lg_cfg = (cfg / 'lazygit/config.yml').read_text()
    assert '"#1A6FA0"' in lg_cfg and 'border: single' in lg_cfg
    yazi_theme = (cfg / 'yazi/theme.toml').read_text()
    assert 'fg = "#1A6FA0"' in yazi_theme
    btop_theme = (cfg / 'btop/themes/terminal-env.theme').read_text()
    assert 'theme[main_bg]="#F6F8FA"' in btop_theme

    human_list = run_theme(home, 'list', '--color=never')
    assert human_list.returncode == 0 and 'active · light' in human_list.stdout

    plain_set = run_theme(home, 'set', 'carbon-amber', '--format=plain')
    assert plain_set.returncode == 0, plain_set.stderr
    assert plain_set.stdout == 'theme\tapplied\tcarbon-amber\tCarbon Amber\tdark\n'

    quiet_set = run_theme(home, 'nordic-ink', '--quiet')
    assert quiet_set.returncode == 0 and quiet_set.stdout == ''
    assert (home / '.local/state/terminal-env/theme').read_text().strip() == 'nordic-ink'

    bad = run_theme(home, 'does-not-exist')
    assert bad.returncode == 2 and 'Unknown theme' in bad.stderr

    bad_name = run_theme(home, '../etc/passwd')
    assert bad_name.returncode == 2 and 'Invalid theme name' in bad_name.stderr

print('theme output: PASS')
