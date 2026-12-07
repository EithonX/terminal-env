#!/usr/bin/env python3
from pathlib import Path
import re
import xml.etree.ElementTree as ET

ROOT = Path(__file__).resolve().parents[1]
readme = (ROOT / 'README.md').read_text(encoding='utf-8')

headings = re.findall(r'^## (.+)$', readme, flags=re.MULTILINE)
required = ['Install', 'What you get', 'Everyday commands', 'Daily keys', 'Backups and recovery', 'Documentation']
for heading in required:
    assert heading in headings, f'missing README section: {heading}'
assert headings.index('Install') < headings.index('What you get') < headings.index('Everyday commands')
assert headings[-1] == 'Documentation'

assert '\nPS> ' not in readme
assert re.search(r'(?m)^\$ ', readme) is None
assert 'shields.io' not in readme

for target in re.findall(r'\[[^\]]+\]\(([^)]+\.(?:md|svg|png|gif))\)', readme):
    assert (ROOT / target).is_file(), f'broken local documentation asset link: {target}'

for name in ('ARCHITECTURE.md', 'SECURITY.md', 'CONTRIBUTING.md', 'CHANGELOG.md'):
    text = (ROOT / name).read_text(encoding='utf-8')
    assert text.startswith('# '), f'{name} needs a single document title'

svg_path = ROOT / 'docs/media/themes.svg'
assert svg_path.is_file(), 'missing docs/media/themes.svg'
ET.fromstring(svg_path.read_text(encoding='utf-8'))

for tape_name in ('overview', 'themes', 'safety'):
    tape = ROOT / f'docs/media/{tape_name}.tape'
    assert tape.is_file(), f'missing VHS tape: {tape}'
    assert f'Output docs/media/{tape_name}.gif' in tape.read_text(encoding='utf-8')

print('docs quality: PASS')
