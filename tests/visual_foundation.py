#!/usr/bin/env python3
import json
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]

SEMANTIC_ROLES = ("bg", "surface", "surface_active", "line", "text", "soft", "muted", "accent", "warning", "danger", "success")


def fail(message: str) -> None:
    raise AssertionError(message)


def read_json(path: str):
    return json.loads((ROOT / path).read_text(encoding="utf-8"))


def read_toml(path: str):
    return tomllib.loads((ROOT / path).read_text(encoding="utf-8"))


def hex_luminance(hex_color: str) -> float:
    h = hex_color.lstrip("#")
    channels = []
    for i in (0, 2, 4):
        c = int(h[i:i + 2], 16) / 255.0
        channels.append(c / 12.92 if c <= 0.03928 else ((c + 0.055) / 1.055) ** 2.4)
    return 0.2126 * channels[0] + 0.7152 * channels[1] + 0.0722 * channels[2]


def contrast_ratio(a: str, b: str) -> float:
    la, lb = hex_luminance(a), hex_luminance(b)
    hi, lo = max(la, lb), min(la, lb)
    return (hi + 0.05) / (lo + 0.05)


def parse_simple_config(path: str):
    values = {}
    palettes = {}
    for raw in (ROOT / path).read_text(encoding="utf-8").splitlines():
        line = raw.strip()
        if not line or line.startswith("#") or "=" not in line:
            continue
        key, value = (part.strip() for part in line.split("=", 1))
        if key == "palette":
            index, color = value.split("=", 1)
            palettes[int(index)] = color.lower()
        elif key not in values:
            values[key] = value.strip('"').lower()
    return values, palettes


themes_dir = ROOT / "dot_config/velm/themes"
theme_files = sorted(themes_dir.glob("*.json"))
if not theme_files:
    fail("theme catalog is empty")

default_manifest = read_json("dot_config/velm/themes/obsidian-slate.json")
EXPECTED = {role: default_manifest[role] for role in SEMANTIC_ROLES}

for tf in theme_files:
    tdata = json.loads(tf.read_text(encoding="utf-8"))
    if tdata.get("name") != tf.stem:
        fail(f"{tf.name}: theme name mismatch")
    if tdata.get("appearance") not in {"dark", "light"}:
        fail(f"{tf.name}: invalid appearance")
    for role in SEMANTIC_ROLES:
        val = tdata.get(role, "")
        if not (isinstance(val, str) and len(val) == 7 and val.startswith("#")):
            fail(f"{tf.name}: invalid hex for {role}: {val}")
    bg = tdata["bg"]
    if contrast_ratio(tdata["text"], bg) < 7.0:
        fail(f"{tf.name}: text/bg contrast below 7.0 ({contrast_ratio(tdata['text'], bg):.2f})")
    for role in ("soft", "accent", "warning", "danger", "success"):
        if contrast_ratio(tdata[role], bg) < 4.5:
            fail(f"{tf.name}: {role}/bg contrast below 4.5 ({contrast_ratio(tdata[role], bg):.2f})")
    if contrast_ratio(tdata["muted"], bg) < 3.0:
        fail(f"{tf.name}: muted/bg contrast below 3.0 ({contrast_ratio(tdata['muted'], bg):.2f})")
    if contrast_ratio(tdata["ansi_7"], bg) < 4.5 or contrast_ratio(tdata["ansi_15"], bg) < 7.0:
        fail(f"{tf.name}: ANSI white/brightWhite unreadable on background")

tokens = read_json("dot_config/velm/theme.json")
if tokens != EXPECTED:
    fail("semantic token manifest differs from the default theme")

omp = read_json("dot_config/oh-my-posh/velm.omp.json")
if omp.get("palette") != EXPECTED:
    fail("Oh My Posh palette is not sourced from the default theme")
plain_palette = omp.get("palettes", {}).get("list", {}).get("plain", {})
if plain_palette != {key: "transparent" for key in EXPECTED}:
    fail("Oh My Posh NO_COLOR palette does not preserve prompt structure without chromatic roles")
if ".Env.NO_COLOR" not in omp.get("palettes", {}).get("template", ""):
    fail("Oh My Posh palette selection does not honor NO_COLOR")
title_tpl = omp.get("console_title_template", "")
if ".SSHSession" in title_tpl:
    fail("console_title_template must not reference segment-only .SSHSession (emits empty OSC 0)")
if ".Env.SSH_CONNECTION" not in title_tpl or ".Folder" not in title_tpl:
    fail("console_title_template must use global .Env.SSH_CONNECTION and .Folder fields")
if "transient_prompt" in omp:
    fail("persistent prompt contract regressed to a transient prompt")
segments = [segment for block in omp.get("blocks", []) if block.get("type") == "prompt" for segment in block.get("segments", [])]
segment_types = [segment.get("type") for segment in segments]
for runtime in ("node", "python", "go", "rust"):
    if runtime in segment_types:
        fail(f"unresolved runtime segment remains in the prompt: {runtime}")
status_segments = [segment for segment in segments if segment.get("type") == "status"]
if len(status_segments) != 1 or status_segments[0].get("options", {}).get("always_enabled") is not False:
    fail("previous-command failure context is not a single exception-only status segment")
exec_segments = [segment for segment in segments if segment.get("type") == "executiontime"]
if len(exec_segments) != 1 or exec_segments[0].get("options", {}).get("threshold", 0) < 1000:
    fail("executiontime segment must be threshold-gated so short commands stay quiet")
prompt_text = json.dumps(segments, ensure_ascii=False)
if "VELM_JOBS" not in prompt_text:
    fail("background jobs indicator is missing from prompt")
if any(0xE000 <= ord(char) <= 0xF8FF for char in prompt_text):
    fail("persistent prompt contains a private-use glyph")
if "{{ if .Root }}#{{ else }}❯{{ end }}" not in prompt_text:
    fail("compact elevated marker is missing")
if omp.get("final_space") and segments[-1].get("template", "").endswith(" "):
    fail("prompt adds a second cursor gap after the final-space setting")
git_options = next(segment["options"] for segment in segments if segment["type"] == "git")
for key in ("branch_icon", "commit_icon", "tag_icon", "no_commits_icon", "rebase_icon", "merge_icon", "cherry_pick_icon", "revert_icon"):
    if key not in git_options:
        fail(f"Git {key} falls back to a font-dependent upstream glyph")

history_config = read_toml("dot_config/atuin/config.toml")
if not history_config.get("history_filter") or "history_filter" in history_config.get("ui", {}):
    fail("Atuin credential filters must be root settings rather than UI settings")

completion = (ROOT / "dot_config/zsh/conf.d/30-completion.zsh").read_text(encoding="utf-8")
if "--border=rounded" in completion or "--border rounded" in completion:
    fail("fzf-tab still uses decorative rounded framing")
if "--style=minimal" not in completion or "--no-color" not in completion:
    fail("fzf-tab does not follow the minimal/NO_COLOR visual contract")
if "VELM_COLOR_MUTED" not in completion:
    fail("Zsh completion format still hardcodes muted color instead of theme token")

tmux = (ROOT / "dot_config/tmux/tmux.conf").read_text(encoding="utf-8")
tmux_escape_time = None
for raw in tmux.splitlines():
    fields = raw.strip().split()
    if len(fields) == 4 and fields[0] in {"set", "set-option"} and fields[1] == "-sg" and fields[2] == "escape-time":
        try:
            tmux_escape_time = int(fields[3])
        except ValueError:
            pass
        break
if tmux_escape_time is None or tmux_escape_time < 20 or tmux_escape_time > 100:
    fail("tmux escape-time must balance crisp Esc response with SSH terminal-query replies (20-100ms)")
for required_tmux in ('default-terminal "tmux-256color"', 'xterm-ghostty:RGB', 'base-index 1', 'pane-base-index 1', 'renumber-windows on', 'mode-keys vi', '#{pane_current_path}', 'local.tmux.conf'):
    if required_tmux not in tmux:
        fail(f"tmux config is missing baseline setting: {required_tmux}")

atuin = read_toml("dot_config/atuin/themes/velm.toml")["colors"]
atuin_expected = {
    "AlertInfo": EXPECTED["accent"],
    "AlertWarn": EXPECTED["warning"],
    "AlertError": EXPECTED["danger"],
    "Annotation": EXPECTED["muted"],
    "Base": EXPECTED["text"],
    "Guidance": EXPECTED["soft"],
    "Important": EXPECTED["accent"],
    "Title": EXPECTED["text"],
    "Muted": EXPECTED["muted"],
    "SyntaxCommand": EXPECTED["accent"],
    "SyntaxFlag": EXPECTED["soft"],
    "SyntaxString": EXPECTED["text"],
    "SyntaxVariable": EXPECTED["soft"],
    "SyntaxOperator": EXPECTED["muted"],
    "SyntaxComment": EXPECTED["muted"],
}
if atuin != atuin_expected:
    fail("Atuin semantic roles do not match default palette")

wt_doc = read_json("dot_config/windows-terminal/velm.json")
wt_profile = next(p for p in wt_doc["profiles"] if p.get("guid") == "{f4fcbca4-728d-4e4d-a520-45a0e623d5ff}")
if wt_profile.get("name") != "velm" or wt_profile.get("suppressApplicationTitle") is not False:
    fail("Windows Terminal profile must use 'velm' name and allow dynamic OSC titles")
if wt_profile.get("tabColor") != EXPECTED["bg"]:
    fail("Windows Terminal profile tabColor does not blend with the canvas background")
if not str(wt_profile.get("icon", "")).endswith("velm.png"):
    fail("Windows Terminal profile is missing custom velm.png icon")
icon_bytes = (ROOT / "dot_config/windows-terminal/velm.png").read_bytes()
if not icon_bytes.startswith(b"\x89PNG\r\n\x1a\n"):
    fail("dot_config/windows-terminal/velm.png is not a valid PNG")

wt = wt_doc["schemes"][0]
for key, role in (
    ("background", "bg"), ("foreground", "text"), ("cursorColor", "accent"),
    ("selectionBackground", "surface_active"), ("red", "danger"), ("green", "success"),
    ("yellow", "warning"), ("cyan", "accent"), ("brightBlack", "muted"),
):
    if wt.get(key) != EXPECTED[role]:
        fail(f"Windows Terminal {key} does not match {role}")

ghostty_text = (ROOT / "dot_config/ghostty/config.tmpl").read_text(encoding="utf-8")
ghostty, ghostty_palette = parse_simple_config("dot_config/ghostty/config.tmpl")
for key, role in (("background", "bg"), ("foreground", "text"), ("cursor-color", "accent"), ("selection-background", "surface_active"), ("split-divider-color", "line")):
    if ghostty.get(key) != EXPECTED[role].lower():
        fail(f"Ghostty {key} does not match {role}")
for index, role in ((1, "danger"), (2, "success"), (3, "warning"), (6, "accent"), (8, "muted")):
    if ghostty_palette.get(index) != EXPECTED[role].lower():
        fail(f"Ghostty ANSI palette index {index} does not match {role}")
if ghostty.get("macos-option-as-alt") != "true" or ghostty.get("window-padding-balance") != "true" or ghostty.get("mouse-hide-while-typing") != "true":
    fail("Ghostty visual polish settings missing")
if "font-feature = calt" not in ghostty_text or "config-file = ?~/.config/velm/local.ghostty" not in ghostty_text:
    fail("Ghostty missing calt or local.ghostty user-override hook")

yazi_cfg = read_toml("dot_config/yazi/yazi.toml")
assert yazi_cfg.get("mgr", {}).get("sort_dir_first") is True
yazi_theme = read_toml("dot_config/yazi/theme.toml")
assert EXPECTED["accent"] in str(yazi_theme.get("mgr", {}).get("cwd", ""))
lg_text = (ROOT / "dot_config/lazygit/config.yml").read_text(encoding="utf-8")
assert EXPECTED["accent"] in lg_text and "border: single" in lg_text
btop_text = (ROOT / "dot_config/btop/themes/velm.theme").read_text(encoding="utf-8")
assert f'theme[main_bg]="{EXPECTED["bg"]}"' in btop_text and f'theme[hi_fg]="{EXPECTED["accent"]}"' in btop_text

print("visual foundation: PASS")
