# shellcheck shell=bash

VELM_BRAND='velm'
VELM_UI_TEXT='#E6EBF0'
VELM_UI_SOFT='#A2ACB7'
VELM_UI_MUTED='#707C88'
VELM_UI_ACCENT='#7CC4E4'
VELM_UI_WARNING='#D6A85F'
VELM_UI_DANGER='#E07880'
VELM_UI_SUCCESS='#8BB594'
VELM_UI_COLOR=0
VELM_UI_WIDTH=80

velm_ui_load_theme() {
  local config_home="${XDG_CONFIG_HOME:-${HOME:+$HOME/.config}}"
  [[ -n $config_home ]] || return 0
  local theme_file="$config_home/velm/theme.json"
  [[ -r $theme_file ]] || return 0
  local k v
  while IFS=$'\t' read -r k v; do
    [[ $v =~ ^#[0-9A-Fa-f]{6}$ ]] || continue
    case "$k" in
      text) VELM_UI_TEXT=$v ;;
      soft) VELM_UI_SOFT=$v ;;
      muted) VELM_UI_MUTED=$v ;;
      accent) VELM_UI_ACCENT=$v ;;
      warning) VELM_UI_WARNING=$v ;;
      danger) VELM_UI_DANGER=$v ;;
      success) VELM_UI_SUCCESS=$v ;;
    esac
  done < <(awk -F'"' '/"[^"]+"[[:space:]]*:[[:space:]]*"#[0-9A-Fa-f]+"/ { print $2 "\t" $4 }' "$theme_file" 2>/dev/null)
}
velm_ui_load_theme

velm_ui_clean_text() {
  local s=${1-}
  if [[ $s == *$'\033'* ]]; then
    s=$(printf '%s\n' "$s" | LC_ALL=C awk '{ gsub(/\033\[[0-9:;<=>?]*[\040-\057]*[@-~]/, ""); if (NR > 1) printf " "; printf "%s", $0 }')
  fi
  printf '%s' "$s" | LC_ALL=C tr '\000-\037\177' ' '
}

velm_ui_hex_escape() {
  local hex=${1#\#} r g b
  r=${hex:0:2}; g=${hex:2:2}; b=${hex:4:2}
  printf '\033[38;2;%d;%d;%dm' "$((16#$r))" "$((16#$g))" "$((16#$b))"
}

velm_ui_init() {
  local format=${1:-human} color=${2:-auto} width=''
  VELM_UI_COLOR=0
  if [[ $format == human ]]; then
    case "$color" in
      always) VELM_UI_COLOR=1 ;;
      never) VELM_UI_COLOR=0 ;;
      auto)
        if [[ -t 1 && -z ${NO_COLOR:-} && ${TERM:-} != dumb ]]; then
          VELM_UI_COLOR=1
        fi
        ;;
      *) return 2 ;;
    esac
  fi

  width=${COLUMNS:-}
  if [[ ! $width =~ ^[0-9]+$ || $width -le 0 ]]; then
    if [[ -t 1 ]] && command -v tput >/dev/null 2>&1; then
      width=$(tput cols 2>/dev/null || true)
    fi
  fi
  [[ $width =~ ^[0-9]+$ && $width -gt 0 ]] || width=80
  VELM_UI_WIDTH=$width
}

velm_ui_style() {
  local role=$1 text color=''
  text=$(velm_ui_clean_text "${2-}")
  if (( ! VELM_UI_COLOR )); then
    printf '%s' "$text"
    return
  fi
  case "$role" in
    title) printf '\033[1m%s\033[0m' "$text"; return ;;
    text) color=$VELM_UI_TEXT ;;
    soft) color=$VELM_UI_SOFT ;;
    muted) color=$VELM_UI_MUTED ;;
    accent) color=$VELM_UI_ACCENT ;;
    warning) color=$VELM_UI_WARNING ;;
    danger) color=$VELM_UI_DANGER ;;
    success) color=$VELM_UI_SUCCESS ;;
    *) printf '%s' "$text"; return ;;
  esac
  velm_ui_hex_escape "$color"
  printf '%s\033[0m' "$text"
}

velm_ui_title() {
  velm_ui_style title "${VELM_BRAND} · $1"
  printf '\n'
}

velm_ui_meta() {
  velm_ui_style muted "$1"
  printf '\n'
}

velm_ui_section() {
  printf '\n'
  velm_ui_style title "$1"
  printf '\n'
}

velm_ui_row() {
  local label=$1 value=${2-} tone=${3:-text} width
  if (( VELM_UI_WIDTH < 72 )); then
    printf '  '
    velm_ui_style soft "$label"
    printf '\n    '
    velm_ui_style "$tone" "$value"
    printf '\n'
    return
  fi
  if (( VELM_UI_WIDTH >= 100 )); then width=20; else width=16; fi
  printf '  '
  velm_ui_style soft "$(printf '%-*s' "$width" "$label")"
  printf '  '
  velm_ui_style "$tone" "$value"
  printf '\n'
}

velm_ui_attention() {
  local status=$1 label=$2 message word tone width
  message=$(velm_ui_clean_text "${3-}")
  case "$status" in
    fail|failure) word='failure'; tone='danger' ;;
    *) word='warning'; tone='warning' ;;
  esac
  if (( VELM_UI_WIDTH < 72 )); then
    printf '  '
    velm_ui_style soft "$label"
    printf '\n    '
    velm_ui_style "$tone" "$word"
    printf ' · %s\n' "$message"
    return
  fi
  if (( VELM_UI_WIDTH >= 100 )); then width=20; else width=16; fi
  printf '  '
  velm_ui_style soft "$(printf '%-*s' "$width" "$label")"
  printf '  '
  velm_ui_style "$tone" "$word"
  printf ' · %s\n' "$message"
}

velm_ui_outcome() {
  local tone=$1 text=$2
  printf '\n'
  velm_ui_style "$tone" "$text"
  printf '\n'
}

velm_ui_json_string() {
  local s
  s=$(velm_ui_clean_text "${1-}")
  s=${s//\\/\\\\}
  s=${s//\"/\\\"}
  printf '"%s"' "$s"
}
