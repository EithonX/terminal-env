#!/usr/bin/env python3
"""Render docs/media/themes.svg deterministically from dot_config/velm/themes/*.json."""
from html import escape
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
THEMES_DIR = ROOT / 'dot_config/velm/themes'
OUT_SVG = ROOT / 'docs/media/themes.svg'

ORDER = ['obsidian-slate', 'alabaster-slate', 'carbon-amber', 'nordic-ink']
SAMPLES = {
    'obsidian-slate': ('api', '~/work/api', 'main', '~2', 'node 22', 'velm doctor', 'Healthy · 18 checks'),
    'alabaster-slate': ('web', '~/work/web', 'feat/ui', '+3', 'py 3.13', 'velm theme alabaster-slate', 'Theme set · alabaster-slate'),
    'carbon-amber': ('ssh · prod-01', 'prod-01  ~/srv', 'release', '↑1', 'go 1.24', 'velm deps status', 'Up to date · 9 dependencies'),
    'nordic-ink': ('core', '~/work/core', 'main', '', 'rust 1.85', 'velm keys', '19 bindings · 4 sections'),
}
SWATCH_ROLES = ('surface', 'surface_active', 'line', 'muted', 'soft', 'text', 'accent', 'success', 'warning', 'danger')
FONT_MONO = "'MonaspiceNe Nerd Font', ui-monospace, 'Cascadia Code', 'JetBrains Mono', SFMono-Regular, Menlo, Consolas, monospace"
FONT_SANS = "-apple-system, BlinkMacSystemFont, 'Segoe UI', Inter, Helvetica, Arial, sans-serif"


def load_themes() -> list[dict]:
    available = {p.stem: json.loads(p.read_text(encoding='utf-8')) for p in sorted(THEMES_DIR.glob('*.json'))}
    ordered = [available[k] for k in ORDER if k in available]
    for name, data in available.items():
        if name not in ORDER:
            ordered.append(data)
    return ordered


def render_card(theme: dict, x: int, y: int, w: int, h: int) -> str:
    name = theme['name']
    label = theme['label']
    appearance = theme['appearance']
    tab_title, path_txt, branch, git_delta, ctx_txt, cmd_txt, outcome_txt = SAMPLES.get(
        name, ('velm', '~/work/app', 'main', '', 'node 22', 'velm doctor', 'Healthy · 18 checks')
    )

    bg = theme['bg']
    surface = theme['surface']
    line = theme['line']
    text = theme['text']
    soft = theme['soft']
    muted = theme['muted']
    accent = theme['accent']
    warning = theme['warning']
    success = theme['success']

    parts = [f'<g transform="translate({x},{y})">']
    parts.append(f'  <rect x="0" y="0" width="{w}" height="{h}" rx="12" fill="{bg}" stroke="{line}" stroke-width="1.2"/>')
    parts.append(f'  <path d="M12 0 H{w-12} Q{w} 0 {w} 12 V38 H0 V12 Q0 0 12 0 Z" fill="{surface}"/>')
    parts.append(f'  <line x1="0" y1="38" x2="{w}" y2="38" stroke="{line}" stroke-width="1"/>')
    for cx in (18, 32, 46):
        parts.append(f'  <circle cx="{cx}" cy="19" r="4" fill="{line}"/>')
    parts.append(f'  <path d="M68 38 V13 Q68 7 74 7 H210 Q216 7 216 13 V38 Z" fill="{bg}"/>')
    parts.append(f'  <path d="M68 38 V13 Q68 7 74 7 H210 Q216 7 216 13 V38" fill="none" stroke="{line}" stroke-width="1"/>')
    parts.append(f'  <line x1="69" y1="38" x2="215" y2="38" stroke="{bg}" stroke-width="2"/>')
    parts.append(f'  <path d="M81 18 L86 22.5 L81 27" fill="none" stroke="{accent}" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/>')
    parts.append(f'  <text x="94" y="26" font-family="{FONT_SANS}" font-size="11.5" font-weight="600" fill="{text}">{escape(tab_title)}</text>')
    parts.append(f'  <text x="{w-16}" y="23" text-anchor="end" font-family="{FONT_SANS}" font-size="11" font-weight="600" fill="{soft}">{escape(label)} · {escape(appearance)}</text>')

    py = 72
    git_span = f'<tspan fill="{soft}">  {escape(branch)}</tspan>'
    if git_delta:
        git_span += f'<tspan fill="{warning}"> {escape(git_delta)}</tspan>'
    cmd_head, *cmd_rest = cmd_txt.split()
    parts.append(
        f'  <text x="20" y="{py}" font-family="{FONT_MONO}" font-size="12.5" xml:space="preserve">'
        f'<tspan fill="{accent}">{escape(path_txt)}</tspan>'
        f'{git_span}'
        f'<tspan fill="{muted}">  {escape(ctx_txt)} │ </tspan>'
        f'<tspan fill="{text}">❯ </tspan>'
        f'<tspan fill="{accent}" font-weight="600">{escape(cmd_head)}</tspan>'
        f'<tspan fill="{text}"> {escape(" ".join(cmd_rest))}</tspan>'
        f'</text>'
    )

    parts.append(f'  <text x="20" y="{py + 28}" font-family="{FONT_MONO}" font-size="12" font-weight="700" fill="{text}">velm · {escape(cmd_rest[0])}</text>')
    parts.append(
        f'  <text x="20" y="{py + 50}" font-family="{FONT_MONO}" font-size="12" xml:space="preserve">'
        f'<tspan fill="{soft}">  Theme     </tspan><tspan fill="{accent}">{escape(name)}</tspan>'
        f'<tspan fill="{muted}">  ({escape(appearance)})</tspan></text>'
    )
    parts.append(f'  <text x="20" y="{py + 72}" font-family="{FONT_MONO}" font-size="12" fill="{success}">{escape(outcome_txt)}</text>')

    parts.append(
        f'  <text x="20" y="{py + 104}" font-family="{FONT_MONO}" font-size="12.5" xml:space="preserve">'
        f'<tspan fill="{accent}">{escape(path_txt)}</tspan>'
        f'<tspan fill="{soft}">  {escape(branch)}</tspan>'
        f'<tspan fill="{muted}"> │ </tspan>'
        f'<tspan fill="{text}">❯</tspan></text>'
    )
    cursor_x = 20 + int((len(path_txt) + len(branch) + 8) * 7.6)
    parts.append(f'  <rect x="{min(cursor_x, w - 30)}" y="{py + 91}" width="2" height="16" rx="1" fill="{accent}"/>')

    sy = h - 30
    parts.append(f'  <line x1="20" y1="{sy - 10}" x2="{w - 20}" y2="{sy - 10}" stroke="{line}" stroke-width="0.8" opacity="0.7"/>')
    parts.append(f'  <text x="20" y="{sy + 12}" font-family="{FONT_MONO}" font-size="10.5" fill="{muted}">{escape(name)}</text>')
    sw_size = 14
    sw_gap = 6
    total_sw = len(SWATCH_ROLES) * sw_size + (len(SWATCH_ROLES) - 1) * sw_gap
    sx = w - 20 - total_sw
    for role in SWATCH_ROLES:
        parts.append(f'  <rect x="{sx}" y="{sy}" width="{sw_size}" height="{sw_size}" rx="3.5" fill="{theme[role]}" stroke="{line}" stroke-width="0.7"/>')
        sx += sw_size + sw_gap
    parts.append('</g>')
    return '\n'.join(parts)


def main() -> None:
    themes = load_themes()
    card_w, card_h, gap, pad = 520, 240, 20, 16
    cols = 2
    rows = (len(themes) + cols - 1) // cols
    width = pad * 2 + cols * card_w + (cols - 1) * gap
    height = pad * 2 + rows * card_h + (rows - 1) * gap

    body = [
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {width} {height}" width="{width}" height="{height}" role="img" aria-label="velm curated editorial themes">',
        '  <title>velm — Curated Editorial Themes</title>',
    ]
    for idx, theme in enumerate(themes):
        r, c = divmod(idx, cols)
        cx = pad + c * (card_w + gap)
        cy = pad + r * (card_h + gap)
        body.append(render_card(theme, cx, cy, card_w, card_h))
    body.append('</svg>\n')

    OUT_SVG.parent.mkdir(parents=True, exist_ok=True)
    OUT_SVG.write_text('\n'.join(body), encoding='utf-8')
    print(f'Rendered {OUT_SVG.relative_to(ROOT)} ({len(themes)} themes)')


if __name__ == '__main__':
    main()
