# Must be last: zsh-syntax-highlighting needs to observe widgets defined above it.
[[ ${TERM:-} != dumb && -z ${NO_COLOR:-} && -r "$XDG_CACHE_HOME/terminal-env/zsh/final.zsh" ]] && source "$XDG_CACHE_HOME/terminal-env/zsh/final.zsh"
if [[ ${TERM:-} != dumb && -z ${NO_COLOR:-} ]] && (( ${+ZSH_HIGHLIGHT_STYLES} )); then
  _te_hl_accent="${TERMINAL_ENV_COLOR_ACCENT:-#7cc4e4}"
  _te_hl_soft="${TERMINAL_ENV_COLOR_SOFT:-#a2acb7}"
  _te_hl_text="${TERMINAL_ENV_COLOR_TEXT:-#e6ebf0}"
  _te_hl_muted="${TERMINAL_ENV_COLOR_MUTED:-#707c88}"
  _te_hl_danger="${TERMINAL_ENV_COLOR_DANGER:-#e07880}"
  ZSH_HIGHLIGHT_STYLES[command]="fg=${_te_hl_accent},bold"
  ZSH_HIGHLIGHT_STYLES[builtin]="fg=${_te_hl_accent}"
  ZSH_HIGHLIGHT_STYLES[function]="fg=${_te_hl_accent}"
  ZSH_HIGHLIGHT_STYLES[alias]="fg=${_te_hl_soft}"
  ZSH_HIGHLIGHT_STYLES[path]="fg=${_te_hl_accent},underline"
  ZSH_HIGHLIGHT_STYLES[single-quoted-argument]="fg=${_te_hl_text}"
  ZSH_HIGHLIGHT_STYLES[double-quoted-argument]="fg=${_te_hl_text}"
  ZSH_HIGHLIGHT_STYLES[comment]="fg=${_te_hl_muted}"
  ZSH_HIGHLIGHT_STYLES[redirection]="fg=${_te_hl_muted}"
  ZSH_HIGHLIGHT_STYLES[commandseparator]="fg=${_te_hl_muted}"
  ZSH_HIGHLIGHT_STYLES[unknown-token]="fg=${_te_hl_danger},bold"
  unset _te_hl_accent _te_hl_soft _te_hl_text _te_hl_muted _te_hl_danger
fi
