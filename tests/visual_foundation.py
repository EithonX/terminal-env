#!/usr/bin/env python3
import json
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]

EXPECTED = {
    "bg": "#0A0E13",
    "surface": "#151B22",
    "surface_active": "#1B232D",
    "line": "#28323D",
    "text": "#E6EBF0",
    "soft": "#A2ACB7",
    "muted": "#707C88",
    "accent": "#7CC4E4",
    "warning": "#D6A85F",
    "danger": "#E07880",
    "success": "#8BB594",
}


def fail(message: str) -> None:
    raise AssertionError(message)


def read_json(path: str):
    return json.loads((ROOT / path).read_text(encoding="utf-8"))


def read_toml(path: str):
    return tomllib.loads((ROOT / path).read_text(encoding="utf-8"))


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


tokens = read_json("dot_config/terminal-env/theme.json")
if tokens != EXPECTED:
    fail("semantic token manifest differs from the design-system palette")

omp = read_json("dot_config/oh-my-posh/terminal.omp.json")
if omp.get("palette") != EXPECTED:
    fail("Oh My Posh palette is not sourced from the semantic design roles")
plain_palette = omp.get("palettes", {}).get("list", {}).get("plain", {})
if plain_palette != {key: "transparent" for key in EXPECTED}:
    fail("Oh My Posh NO_COLOR palette does not preserve prompt structure without chromatic roles")
if ".Env.NO_COLOR" not in omp.get("palettes", {}).get("template", ""):
    fail("Oh My Posh palette selection does not honor NO_COLOR")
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
if "TERMINAL_ENV_JOBS" not in json.dumps(segments, ensure_ascii=False):
    fail("background jobs indicator is missing from prompt")
prompt_text = json.dumps(segments, ensure_ascii=False)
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
for legacy_color in ("#98a6b3", "#f38ba8"):
    if legacy_color in completion.lower():
        fail("Zsh completion retains a legacy non-semantic color")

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
if 'default-terminal "tmux-256color"' not in tmux:
    fail("tmux default-terminal is not set to tmux-256color")
if 'xterm-ghostty:RGB' not in tmux:
    fail("tmux terminal-features does not include Ghostty truecolor support")
for required_tmux in ('base-index 1', 'pane-base-index 1', 'renumber-windows on', 'mode-keys vi', '#{pane_current_path}'):
    if required_tmux not in tmux:
        fail(f"tmux config is missing ergonomics baseline: {required_tmux}")

atuin = read_toml("dot_config/atuin/themes/terminal-env.toml")["colors"]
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
    fail("Atuin semantic roles do not match the Terminal Environment palette")

wt_doc = read_json("dot_config/windows-terminal/terminal-env.json")
wt_profile = next(p for p in wt_doc["profiles"] if p.get("guid") == "{f4fcbca4-728d-4e4d-a520-45a0e623d5ff}")
if wt_profile.get("name") != "Terminal" or wt_profile.get("suppressApplicationTitle") is not False:
    fail("Windows Terminal profile must use the concise 'Terminal' name and allow dynamic OSC titles")
if wt_profile.get("tabColor") != EXPECTED["bg"]:
    fail("Windows Terminal profile tabColor does not blend with the canvas background")
wt = wt_doc["schemes"][0]
wt_expected = {
    "background": EXPECTED["bg"],
    "foreground": EXPECTED["text"],
    "cursorColor": EXPECTED["accent"],
    "selectionBackground": EXPECTED["surface_active"],
    "red": EXPECTED["danger"],
    "green": EXPECTED["success"],
    "yellow": EXPECTED["warning"],
    "cyan": EXPECTED["accent"],
    "brightBlack": EXPECTED["muted"],
}
for key, value in wt_expected.items():
    if wt.get(key) != value:
        fail(f"Windows Terminal {key} does not match its semantic role")

ghostty, ghostty_palette = parse_simple_config("dot_config/ghostty/config.tmpl")
ghostty_expected = {
    "background": EXPECTED["bg"].lower(),
    "foreground": EXPECTED["text"].lower(),
    "cursor-color": EXPECTED["accent"].lower(),
    "selection-background": EXPECTED["surface_active"].lower(),
}
for key, value in ghostty_expected.items():
    if ghostty.get(key) != value:
        fail(f"Ghostty {key} does not match its semantic role")
for index, role in ((1, "danger"), (2, "success"), (3, "warning"), (6, "accent"), (8, "muted")):
    if ghostty_palette.get(index) != EXPECTED[role].lower():
        fail(f"Ghostty ANSI palette index {index} does not match {role}")
if ghostty.get("macos-option-as-alt") != "true":
    fail("Ghostty must enable macos-option-as-alt so Alt+C works on macOS")
if ghostty.get("split-divider-color") != EXPECTED["line"].lower():
    fail("Ghostty split-divider-color does not match semantic line role")
if "font-feature = calt" not in (ROOT / "dot_config/ghostty/config.tmpl").read_text(encoding="utf-8"):
    fail("Ghostty does not enable Monaspace texture healing (calt)")
if ghostty.get("window-padding-balance") != "true" or ghostty.get("mouse-hide-while-typing") != "true":
    fail("Ghostty is missing visual polish defaults (window-padding-balance, mouse-hide-while-typing)")

themes_dir = ROOT / "dot_config/terminal-env/themes"
theme_files = sorted(themes_dir.glob("*.json"))
assert [p.stem for p in theme_files] == ["alabaster-slate", "carbon-amber", "nordic-ink", "obsidian-slate"], [p.stem for p in theme_files]
omp_palettes = omp.get("palettes", {}).get("list", {})
for tf in theme_files:
    tdata = json.loads(tf.read_text(encoding="utf-8"))
    assert tdata.get("name") == tf.stem
    assert tdata.get("appearance") in {"dark", "light"}
    for role in EXPECTED:
        val = tdata.get(role, "")
        assert isinstance(val, str) and len(val) == 7 and val.startswith("#"), f"{tf.name} bad {role}: {val}"
    assert omp_palettes.get(tf.stem) == {k: tdata[k] for k in EXPECTED}, f"OMP palette drift for {tf.stem}"
    if tf.stem == "obsidian-slate":
        assert {k: tdata[k] for k in EXPECTED} == EXPECTED

yazi_cfg = read_toml("dot_config/yazi/yazi.toml")
assert yazi_cfg.get("mgr", {}).get("sort_dir_first") is True, "Yazi should sort directories first"
yazi_theme = read_toml("dot_config/yazi/theme.toml")
assert yazi_theme.get("mgr", {}).get("cwd", {}).get("fg") == EXPECTED["accent"] if isinstance(yazi_theme.get("mgr", {}).get("cwd"), dict) else EXPECTED["accent"] in str(yazi_theme.get("mgr", {}).get("cwd", ""))
lg_text = (ROOT / "dot_config/lazygit/config.yml").read_text(encoding="utf-8")
assert EXPECTED["accent"] in lg_text and "border: single" in lg_text, "lazygit theme drifted from Obsidian Slate"
btop_text = (ROOT / "dot_config/btop/themes/terminal-env.theme").read_text(encoding="utf-8")
assert f'theme[main_bg]="{EXPECTED["bg"]}"' in btop_text and f'theme[hi_fg]="{EXPECTED["accent"]}"' in btop_text

print("visual foundation: PASS")
