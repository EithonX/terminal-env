if [[ -t 1 && ${TERM:-} != dumb && -z ${NO_COLOR:-} && ${VELM_NO_WELCOME:-0} != 1 && ${VELM_PROFILE:-} != minimal ]]; then
  _velm_state="${XDG_STATE_HOME:-$HOME/.local/state}/velm"
  if [[ -f "$_velm_state/profile" && ! -f "$_velm_state/welcomed" ]]; then
    print -P "%F{${VELM_COLOR_ACCENT:-#7cc4e4}}velm%f %F{${VELM_COLOR_MUTED:-#707c88}}· ready  (velm keys · velm theme list · velm doctor)%f"
    : > "$_velm_state/welcomed" 2>/dev/null || true
  fi
  unset _velm_state
fi

local _velm_local="$XDG_CONFIG_HOME/velm/local.zsh"
[[ -r "$_velm_local" ]] && source "$_velm_local"
unset _velm_local
