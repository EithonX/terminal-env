_zsh_autosuggest_strategy_terminal_env_autosuggest() {
  emulate -L zsh
  typeset -g suggestion
  local buffer=$1 candidate=''
  suggestion=''

  [[ -n $buffer ]] || return 0

  _zsh_autosuggest_strategy_history "$buffer"
  candidate=$suggestion
  if [[ -n $candidate && $candidate != "$buffer" ]]; then
    suggestion=$candidate
    return 0
  fi

  if [[ ${TERMINAL_ENV_AUTOSUGGEST_COMPLETION:-1} == 0 || $buffer == *$'\n'* || $buffer == *$'\r'* ]] || (( ${#buffer} > 180 )); then
    return 0
  fi

  _zsh_autosuggest_strategy_completion "$buffer"
}

_autosuggest_plugin="$HOME/.local/share/terminal-env/zsh-plugins/zsh-autosuggestions/zsh-autosuggestions.zsh"
if [[ -r $_autosuggest_plugin ]]; then
  # Override Atuin's strategy so Atuin handles Ctrl+R without competing on ghost text.
  typeset -ga ZSH_AUTOSUGGEST_STRATEGY
  ZSH_AUTOSUGGEST_STRATEGY=(terminal_env_autosuggest)
  ZSH_AUTOSUGGEST_USE_ASYNC=1
  if [[ -n ${NO_COLOR:-} ]]; then
    ZSH_AUTOSUGGEST_HIGHLIGHT_STYLE='dim'
  else
    ZSH_AUTOSUGGEST_HIGHLIGHT_STYLE="fg=${TERMINAL_ENV_COLOR_MUTED:-#707c88}"
  fi
  ZSH_AUTOSUGGEST_BUFFER_MAX_SIZE=512
  source "$_autosuggest_plugin"

  bindkey '^[[1;5C' forward-word
  bindkey '^[[5C' forward-word
fi
unset _autosuggest_plugin
