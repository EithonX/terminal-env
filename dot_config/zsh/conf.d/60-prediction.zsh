# Inline suggestions favor instant history recall and fall back to Zsh completion
# only when history has no hit. Tab remains explicit fzf-tab completion; Ctrl+R remains Atuin.
_zsh_autosuggest_strategy_terminal_env_autosuggest() {
  emulate -L zsh
  typeset -g suggestion
  local buffer=$1 candidate=''
  suggestion=''

  [[ -n $buffer ]] || return 0

  # Always try in-memory history first so normal typing never spawns a zpty completer.
  _zsh_autosuggest_strategy_history "$buffer"
  candidate=$suggestion
  if [[ -n $candidate && $candidate != "$buffer" ]]; then
    suggestion=$candidate
    return 0
  fi

  # Large or multiline buffers are usually pasted/generated commands. Avoid
  # invoking arbitrary CLI completers for those or when explicitly disabled.
  if [[ ${TERMINAL_ENV_AUTOSUGGEST_COMPLETION:-1} == 0 || $buffer == *$'\n'* || $buffer == *$'\r'* ]] || (( ${#buffer} > 180 )); then
    return 0
  fi

  _zsh_autosuggest_strategy_completion "$buffer"
}

_autosuggest_plugin="$HOME/.local/share/terminal-env/zsh-plugins/zsh-autosuggestions/zsh-autosuggestions.zsh"
if [[ -r $_autosuggest_plugin ]]; then
  # Atuin deliberately adds its own zsh-autosuggestions strategy during init.
  # Override it here: Atuin owns Ctrl+R/history recording, not per-keystroke
  # ghost text. This also avoids its CLI query path competing with completion.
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

  # Common xterm/Windows Terminal Ctrl+Right sequences. forward-word is a
  # native partial-accept widget wrapped by zsh-autosuggestions.
  bindkey '^[[1;5C' forward-word
  bindkey '^[[5C' forward-word
fi
unset _autosuggest_plugin
