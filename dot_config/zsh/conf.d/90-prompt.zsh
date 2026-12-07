# Prompt must fail open. --strict resolves the binary through PATH after upgrades.
zmodload zsh/datetime 2>/dev/null || true
zmodload -F zsh/stat b:zstat 2>/dev/null || true
zmodload zsh/parameter 2>/dev/null || true
typeset -g _TERMINAL_ENV_CONTEXT_CACHE_KEY=''
typeset -g _TERMINAL_ENV_CONTEXT_CACHE_AT=0
typeset -g _TERMINAL_ENV_CONTEXT_FP=''

function _terminal_env_context_fingerprint() {
  _TERMINAL_ENV_CONTEXT_FP=''
  (( $+builtins[zstat] )) || return 0
  local f mtime
  for f in .nvmrc .node-version .python-version .tool-versions .mise.toml mise.toml package.json pyproject.toml go.work go.mod rust-toolchain rust-toolchain.toml Cargo.toml .git/HEAD; do
    if [[ -e $f ]] && zstat -A mtime +mtime -- "$f" 2>/dev/null; then
      _TERMINAL_ENV_CONTEXT_FP+="${f}:${mtime[1]};"
    fi
  done
}

function set_poshcontext() {
  if (( ${#jobstates} > 0 )); then
    export TERMINAL_ENV_JOBS="${#jobstates}"
  else
    export TERMINAL_ENV_JOBS=''
  fi
  _terminal_env_context_fingerprint
  local key="${PWD}|${PATH}|${VIRTUAL_ENV:-}|${CONDA_PREFIX:-}|${PYENV_VERSION:-}|${RUSTUP_TOOLCHAIN:-}|${GOTOOLCHAIN:-}|${_TERMINAL_ENV_CONTEXT_FP}"
  local now=${EPOCHSECONDS:-0}
  local ttl=${TERMINAL_ENV_CONTEXT_TTL:-}
  if [[ ! $ttl =~ ^[0-9]+$ ]]; then
    if (( $+builtins[zstat] )); then ttl=60; else ttl=5; fi
  fi
  if [[ $key != $_TERMINAL_ENV_CONTEXT_CACHE_KEY || $now -eq 0 || $(( now - _TERMINAL_ENV_CONTEXT_CACHE_AT )) -ge $ttl ]]; then
    local resolver="$HOME/.local/bin/terminal-context"
    local record state text
    if [[ -x $resolver ]]; then
      record="$("$resolver" --prompt-record 2>/dev/null)" || record=$'normal\t'
    else
      record=$'normal\t'
    fi
    if [[ $record == *$'\t'* ]]; then
      state=${record%%$'\t'*}
      text=${record#*$'\t'}
    else
      state=normal
      text=''
    fi
    export TERMINAL_ENV_PROJECT_CONTEXT=$text
    export TERMINAL_ENV_PROJECT_CONTEXT_STATE=$state
    _TERMINAL_ENV_CONTEXT_CACHE_KEY=$key
    _TERMINAL_ENV_CONTEXT_CACHE_AT=$now
  fi
}
function _terminal_env_render_fallback_prompt() {
  set_poshcontext
  local c_soft="${TERMINAL_ENV_COLOR_SOFT:-#a2acb7}"
  local c_muted="${TERMINAL_ENV_COLOR_MUTED:-#707c88}"
  local c_accent="${TERMINAL_ENV_COLOR_ACCENT:-#7cc4e4}"
  local c_warning="${TERMINAL_ENV_COLOR_WARNING:-#d6a85f}"
  local c_danger="${TERMINAL_ENV_COLOR_DANGER:-#e07880}"
  local c_text="${TERMINAL_ENV_COLOR_TEXT:-#e6ebf0}"
  local host_plain='' host_rich='' marker project project_part='' jobs_plain='' jobs_rich=''
  if [[ -n ${SSH_CONNECTION:-}${SSH_TTY:-} ]]; then
    host_plain='%m  '
    host_rich="%F{${c_soft}}%m%f  "
  fi
  if (( EUID == 0 )); then marker='#'; else marker='❯'; fi
  project=${TERMINAL_ENV_PROJECT_CONTEXT:-}
  project=${project//\%/%%}
  if [[ -n $project ]]; then project_part="  $project"; fi
  if [[ -n ${TERMINAL_ENV_JOBS:-} ]]; then
    jobs_plain="  &${TERMINAL_ENV_JOBS}"
    jobs_rich="  %F{${c_soft}}&${TERMINAL_ENV_JOBS}%f"
  fi
  if [[ ${TERM:-} == dumb || -n ${NO_COLOR:-} ]]; then
    PROMPT="${host_plain}%~${project_part}${jobs_plain} │ ${marker} "
    return
  fi
  if [[ -n $project_part ]]; then
    if [[ ${TERMINAL_ENV_PROJECT_CONTEXT_STATE:-normal} == warning ]]; then
      project_part="%F{${c_warning}}${project_part}%f"
    else
      project_part="%F{${c_muted}}${project_part}%f"
    fi
  fi
  if (( EUID == 0 )); then
    PROMPT="${host_rich}%F{${c_accent}}%~%f${project_part}${jobs_rich} %F{${c_muted}}│%f %F{${c_danger}}#%f "
  else
    PROMPT="${host_rich}%F{${c_accent}}%~%f${project_part}${jobs_rich} %F{${c_muted}}│%f %F{${c_text}}❯%f "
  fi
}
function _terminal_env_enable_fallback_prompt() {
  autoload -Uz add-zsh-hook
  add-zsh-hook precmd _terminal_env_render_fallback_prompt
  _terminal_env_render_fallback_prompt
}

if [[ ${TERM:-} != dumb ]] && (( $+commands[oh-my-posh] )) && [[ -r "$XDG_CONFIG_HOME/oh-my-posh/terminal.omp.json" ]]; then
  # The initializer owns per-shell session state; never cache its output across
  # shells. Check the producer before eval: eval of empty output succeeds.
  if _terminal_env_prompt_init=$(oh-my-posh init zsh --strict --config "$XDG_CONFIG_HOME/oh-my-posh/terminal.omp.json" 2>/dev/null) && [[ -n $_terminal_env_prompt_init ]]; then
    eval "$_terminal_env_prompt_init" || _terminal_env_enable_fallback_prompt
  else
    _terminal_env_enable_fallback_prompt
  fi
  unset _terminal_env_prompt_init
else
  _terminal_env_enable_fallback_prompt
fi
