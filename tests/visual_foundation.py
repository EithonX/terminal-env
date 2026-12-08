#!/usr/bin/env python3
import json
import math
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]

SEMANTIC_ROLES = ("bg", "surface", "surface_active", "line", "text", "soft", "muted", "accent", "warning", "danger", "success")
CHROMATIC_ROLES = ("accent", "warning", "danger", "success")


def fail(message: str) -> None:
    raise AssertionError(message)


def read_json(path: str):
    return json.loads((ROOT / path).read_text(encoding="utf-8"))


def read_toml(path: str):
    return tomllib.loads((ROOT / path).read_text(encoding="utf-8"))


def hex_to_linear_rgb(hex_color: str) -> tuple[float, float, float]:
    h = hex_color.lstrip("#")
    out = []
    for i in (0, 2, 4):
        c = int(h[i:i + 2], 16) / 255.0
        out.append(c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4)
    return out[0], out[1], out[2]


def hex_luminance(hex_color: str) -> float:
    r, g, b = hex_to_linear_rgb(hex_color)
    return 0.2126 * r + 0.7152 * g + 0.0722 * b


def contrast_ratio(a: str, b: str) -> float:
    la, lb = hex_luminance(a), hex_luminance(b)
    hi, lo = max(la, lb), min(la, lb)
    return (hi + 0.05) / (lo + 0.05)


def oklch_hue(hex_color: str) -> float:
    r, g, b = hex_to_linear_rgb(hex_color)
    l = 0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b
    m = 0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b
    s = 0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b
    l_, m_, s_ = l ** (1 / 3), m ** (1 / 3), s ** (1 / 3)
    a = 1.9779984951 * l_ - 2.4285922050 * m_ + 0.4505937099 * s_
    b_ = 0.0259040371 * l_ + 0.7827717662 * m_ - 0.8086757660 * s_
    return math.degrees(math.atan2(b_, a)) % 360.0


def hue_distance(h1: float, h2: float) -> float:
    d = abs(h1 - h2) % 360.0
    return min(d, 360.0 - d)


def parse_simple_config(path: str):
    values = {}
    for raw in (ROOT / path).read_text(encoding="utf-8").splitlines():
        line = raw.strip()
        if not line or line.startswith("#") or "=" not in line:
            continue
        key, value = (part.strip() for part in line.split("=", 1))
        if key not in values:
            values[key] = value.strip('"').lower()
    return values


themes_dir = ROOT / "dot_config/velm/themes"
theme_files = sorted(themes_dir.glob("*.json"))
if not theme_files:
    fail("theme catalog is empty")

default_manifest = read_json("dot_config/velm/themes/obsidian-slate.json")
EXPECTED = {role: default_manifest[role] for role in SEMANTIC_ROLES}

dark_accents: list[tuple[str, float]] = []
for tf in theme_files:
    tdata = json.loads(tf.read_text(encoding="utf-8"))
    if tdata.get("name") != tf.stem:
        fail(f"{tf.name}: theme name mismatch")
    appearance = tdata.get("appearance")
    if appearance not in {"dark", "light"}:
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
    if contrast_ratio(tdata["muted"], bg) < 3.5:
        fail(f"{tf.name}: muted/bg contrast below 3.5 ({contrast_ratio(tdata['muted'], bg):.2f})")

    for i in range(len(CHROMATIC_ROLES)):
        for j in range(i + 1, len(CHROMATIC_ROLES)):
            r1, r2 = CHROMATIC_ROLES[i], CHROMATIC_ROLES[j]
            hd = hue_distance(oklch_hue(tdata[r1]), oklch_hue(tdata[r2]))
            if hd < 28.0:
                fail(f"{tf.name}: semantic hue collision between {r1} and {r2} ({hd:.1f} deg)")

    for idx in (1, 2, 3, 4, 5, 6, 9, 10, 11, 12, 13, 14):
        c = contrast_ratio(tdata[f"ansi_{idx}"], bg)
        if c < 4.0:
            fail(f"{tf.name}: ansi_{idx}/bg contrast below 4.0 ({c:.2f})")

    if appearance == "dark":
        if tdata["ansi_0"].lower() == bg.lower() or contrast_ratio(tdata["ansi_0"], bg) < 1.2:
            fail(f"{tf.name}: dark ansi_0 must be lifted above canvas bg")
        if contrast_ratio(tdata["ansi_7"], bg) < 4.5 or contrast_ratio(tdata["ansi_15"], bg) < 7.0:
            fail(f"{tf.name}: dark ANSI white/brightWhite unreadable on background")
        if contrast_ratio(tdata["ansi_15"], tdata["ansi_0"]) < 7.0:
            fail(f"{tf.name}: dark ansi_15/ansi_0 badge contrast below 7.0")
        dark_accents.append((tf.stem, oklch_hue(tdata["accent"])))
    else:
        if tdata["ansi_0"].lower() == tdata["ansi_15"].lower():
            fail(f"{tf.name}: light ansi_0 and ansi_15 must not be identical")
        if contrast_ratio(tdata["ansi_0"], bg) < 7.0 or contrast_ratio(tdata["ansi_8"], bg) < 3.5:
            fail(f"{tf.name}: light ansi_0/ansi_8 unreadable on background")
        if contrast_ratio(tdata["ansi_0"], tdata["ansi_7"]) < 7.0 or contrast_ratio(tdata["ansi_0"], tdata["ansi_15"]) < 10.0:
            fail(f"{tf.name}: light ANSI black-on-white badge contrast too low")
        if not (hex_luminance(tdata["ansi_15"]) > hex_luminance(tdata["ansi_7"]) > hex_luminance(tdata["ansi_8"]) > hex_luminance(tdata["ansi_0"])):
            fail(f"{tf.name}: light ANSI neutral luminance order must be ansi_15 > ansi_7 > ansi_8 > ansi_0")

for i in range(len(dark_accents)):
    for j in range(i + 1, len(dark_accents)):
        (n1, h1), (n2, h2) = dark_accents[i], dark_accents[j]
        if hue_distance(h1, h2) < 40.0:
            fail(f"dark themes {n1} and {n2} have near-duplicate accent hues ({hue_distance(h1, h2):.1f} deg)")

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
if "console_title_template" in omp:
    fail("velm.omp.json must not set console_title_template; shell hooks own OSC 0 / WindowTitle exclusively")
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
if "#(whoami)" in tmux:
    fail("tmux.conf must not fork #(whoami) on every status interval")
for required_tmux in ('default-terminal "tmux-256color"', 'xterm-ghostty:RGB', 'base-index 1', 'pane-base-index 1', 'renumber-windows on', 'mode-keys vi', '#{pane_current_path}', 'generated/tmux.theme', 'local.tmux.conf'):
    if required_tmux not in tmux:
        fail(f"tmux config is missing baseline setting: {required_tmux}")
if tmux.index("generated/tmux.theme") > tmux.index("local.tmux.conf"):
    fail("tmux generated theme include must precede local.tmux.conf so user overrides win")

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

vivid_text = (ROOT / "dot_config/vivid/themes/velm.yml").read_text(encoding="utf-8")
for required_vivid in ("success:", "purple:", "executable_file: { foreground: success, font-style: bold }", "source: { foreground: text }", "archives: { foreground: purple }"):
    if required_vivid not in vivid_text:
        fail(f"vivid theme is missing semantic tier: {required_vivid}")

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
    ("selectionBackground", "surface_active"), ("black", "ansi_0"), ("red", "danger"),
    ("green", "success"), ("yellow", "warning"), ("purple", "ansi_5"),
    ("cyan", "accent"), ("white", "ansi_7"), ("brightBlack", "muted"), ("brightWhite", "ansi_15"),
):
    if wt.get(key) != default_manifest[role]:
        fail(f"Windows Terminal {key} does not match {role}")

ghostty_text = (ROOT / "dot_config/ghostty/config.tmpl").read_text(encoding="utf-8")
ghostty = parse_simple_config("dot_config/ghostty/config.tmpl")
if "background" in ghostty or "palette" in ghostty:
    fail("Ghostty static template must delegate colors to generated/ghostty.theme")
if ghostty.get("macos-option-as-alt") != "true" or ghostty.get("window-padding-balance") != "true" or ghostty.get("mouse-hide-while-typing") != "true":
    fail("Ghostty visual polish settings missing")
if "font-feature = calt" not in ghostty_text or "config-file = ?~/.config/velm/generated/ghostty.theme" not in ghostty_text or "config-file = ?~/.config/velm/local.ghostty" not in ghostty_text:
    fail("Ghostty missing calt or generated/local theme includes")
if ghostty_text.index("generated/ghostty.theme") > ghostty_text.index("local.ghostty"):
    fail("Ghostty generated theme include must precede local.ghostty so user overrides win")

yazi_cfg = read_toml("dot_config/yazi/yazi.toml")
assert yazi_cfg.get("mgr", {}).get("sort_dir_first") is True
yazi_theme = read_toml("dot_config/yazi/theme.toml")
assert EXPECTED["accent"] in str(yazi_theme.get("mgr", {}).get("cwd", ""))
lg_text = (ROOT / "dot_config/lazygit/config.yml").read_text(encoding="utf-8")
assert EXPECTED["accent"] in lg_text and "border: single" in lg_text
btop_text = (ROOT / "dot_config/btop/themes/velm.theme").read_text(encoding="utf-8")
assert f'theme[main_bg]="{EXPECTED["bg"]}"' in btop_text and f'theme[hi_fg]="{EXPECTED["accent"]}"' in btop_text

print("visual foundation: PASS")
