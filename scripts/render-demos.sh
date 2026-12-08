#!/usr/bin/env bash
set -Eeuo pipefail

ROOT=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)
# shellcheck source=scripts/lib/common.sh
source "$ROOT/scripts/lib/common.sh"

svg_only=0
check_only=0
targets=()

usage(){ cat <<'USAGE'
Usage: ./scripts/render-demos.sh [--svg-only] [--check] [overview|themes|safety ...]

Renders docs/media/themes.svg and reproducible VHS terminal GIFs inside an
isolated sandbox home so local usernames, history, and paths are never leaked.
USAGE
}

while (($#)); do
  case "$1" in
    --svg-only) svg_only=1; shift ;;
    --check) check_only=1; shift ;;
    -h|--help) usage; exit 0 ;;
    overview|themes|safety) targets+=("$1"); shift ;;
    *) die "Unknown argument: $1" ;;
  esac
done

((${#targets[@]})) || targets=(overview themes safety)

have python3 || die "python3 is required to render docs/media/themes.svg."
python3 "$ROOT/docs/media/render_theme_card.py"

if (( check_only )); then
  for name in "${targets[@]}"; do
    tape="$ROOT/docs/media/${name}.tape"
    [[ -r $tape ]] || die "Missing tape: $tape"
    grep -q "^Output docs/media/${name}.gif$" "$tape" || die "Invalid Output directive in $tape"
  done
  ok "Demo assets and VHS tape definitions verified."
  exit 0
fi

(( svg_only )) && exit 0

have vhs || die "vhs is required to record GIF demos (https://github.com/charmbracelet/vhs)."
have zsh || die "zsh is required to record GIF demos."
have git || die "git is required to build the demo sandbox."

sandbox=$(mktemp -d)
cleanup(){ rm -rf -- "$sandbox"; }
trap cleanup EXIT

demo_home="$sandbox/home"
mkdir -p "$demo_home/.config" "$demo_home/.cache" "$demo_home/.local/bin" "$demo_home/.local/lib/velm" "$demo_home/.local/state/velm/backups/transactions" "$demo_home/.local/state/velm/backups/manual" "$demo_home/work/api"

cp -a "$ROOT/dot_config/velm" "$demo_home/.config/velm"
cp -a "$ROOT/dot_config/oh-my-posh" "$demo_home/.config/oh-my-posh"
cp -a "$ROOT/dot_config/atuin" "$demo_home/.config/atuin"
cp -a "$ROOT/dot_config/vivid" "$demo_home/.config/vivid"
cp -a "$ROOT/dot_config/lazygit" "$demo_home/.config/lazygit"
cp -a "$ROOT/dot_config/yazi" "$demo_home/.config/yazi"
cp -a "$ROOT/dot_config/btop" "$demo_home/.config/btop"
cp -a "$ROOT/dot_config/zsh" "$demo_home/.config/zsh"
mv "$demo_home/.config/zsh/dot_zshrc" "$demo_home/.config/zsh/.zshrc"
mv "$demo_home/.config/zsh/dot_zprofile" "$demo_home/.config/zsh/.zprofile"
cat > "$demo_home/.config/zsh/conf.d/00-profile.zsh" <<'EOF'
export VELM_PROFILE='workstation'
export VELM_SCHEMA_VERSION='10'
if [[ -r "${XDG_CONFIG_HOME:-$HOME/.config}/velm/theme.zsh" ]]; then
  source "${XDG_CONFIG_HOME:-$HOME/.config}/velm/theme.zsh"
fi
EOF
rm -f -- "$demo_home/.config/zsh/conf.d/00-profile.zsh.tmpl"
cat > "$demo_home/.zshenv" <<'EOF'
export XDG_CONFIG_HOME="${XDG_CONFIG_HOME:-$HOME/.config}"
export XDG_CACHE_HOME="${XDG_CACHE_HOME:-$HOME/.cache}"
export XDG_DATA_HOME="${XDG_DATA_HOME:-$HOME/.local/share}"
export XDG_STATE_HOME="${XDG_STATE_HOME:-$HOME/.local/state}"
export ZDOTDIR="$XDG_CONFIG_HOME/zsh"
case ":${PATH}:" in *":${HOME}/.local/bin:"*) ;; *) export PATH="${HOME}/.local/bin:${PATH}" ;; esac
EOF

cp -a "$ROOT/dot_local/lib/velm/output.sh" "$demo_home/.local/lib/velm/output.sh"
for exe in "$ROOT"/dot_local/bin/executable_velm*; do
  base=${exe##*/}
  cp -a "$exe" "$demo_home/.local/bin/${base#executable_}"
  chmod 0755 "$demo_home/.local/bin/${base#executable_}"
done

demo_source="$demo_home/.local/share/velm/source"
mkdir -p "$demo_source"
cp "$ROOT/VERSION" "$ROOT/versions.env" "$demo_source/"
git -C "$demo_source" init -q -b master
git -C "$demo_source" config user.name 'velm'
git -C "$demo_source" config user.email 'velm@example.invalid'
git -C "$demo_source" add .
git -C "$demo_source" commit -qm 'initial'
prev_rev=$(git -C "$demo_source" rev-parse HEAD)
printf '# demo revision\n' >> "$demo_source/versions.env"
git -C "$demo_source" add .
git -C "$demo_source" commit -qm 'release'

printf 'workstation\n' > "$demo_home/.local/state/velm/profile"
printf '10\n' > "$demo_home/.local/state/velm/schema-version"
printf '%s\n' "$prev_rev" > "$demo_home/.local/state/velm/previous-commit"
printf '%s\n' "$demo_home/.local/state/velm/backups/transactions/install-demo" > "$demo_home/.local/state/velm/original-backup"
printf '1\n' > "$demo_home/.local/state/velm/welcomed"
mkdir -p "$demo_home/.local/state/velm/backups/transactions/install-demo"

cat > "$demo_home/.config/velm/local.zsh" <<'EOF'
_velm_demo_osc() {
  local f="$HOME/.config/velm/themes/$1.json"
  [[ -r $f ]] || return 0
  local bg fg cur
  bg=$(awk -F'"' '$2=="bg"{print $4;exit}' "$f")
  fg=$(awk -F'"' '$2=="text"{print $4;exit}' "$f")
  cur=$(awk -F'"' '$2=="accent"{print $4;exit}' "$f")
  printf '\033]11;%s\007\033]10;%s\007\033]12;%s\007' "$bg" "$fg" "$cur"
}
EOF

api="$demo_home/work/api"
git -C "$api" init -q -b main
git -C "$api" config user.name 'demo'
git -C "$api" config user.email 'demo@example.invalid'
printf '22\n' > "$api/.nvmrc"
cat > "$api/package.json" <<'EOF'
{
  "name": "velm-demo-api",
  "engines": { "node": ">=22" }
}
EOF
cat > "$api/pyproject.toml" <<'EOF'
[project]
name = "velm-demo-worker"
requires-python = ">=3.12"
EOF
mkdir -p "$api/src"
printf 'export const ok = true;\n' > "$api/src/server.ts"
printf 'def run():\n    return True\n' > "$api/src/worker.py"
git -C "$api" add .
git -C "$api" commit -qm 'seed demo project'
printf '// local change\n' >> "$api/src/server.ts"

host_bin="$HOME/.local/bin"
for name in "${targets[@]}"; do
  say "Recording docs/media/${name}.gif"
  (
    cd "$ROOT"
    HOME="$demo_home" \
    XDG_CONFIG_HOME="$demo_home/.config" \
    XDG_CACHE_HOME="$demo_home/.cache" \
    XDG_DATA_HOME="$demo_home/.local/share" \
    XDG_STATE_HOME="$demo_home/.local/state" \
    ZDOTDIR="$demo_home/.config/zsh" \
    PATH="$demo_home/.local/bin:$host_bin:$PATH" \
    VELM_GHOSTTY_LIVE_RELOAD=0 \
    vhs "docs/media/${name}.tape"
  )
done
ok "Rendered demos: ${targets[*]}"
