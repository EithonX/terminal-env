zmodload zsh/datetime 2>/dev/null || true
zmodload -F zsh/stat b:zstat 2>/dev/null || true
zmodload zsh/parameter 2>/dev/null || true
typeset -g _VELM_CONTEXT_CACHE_KEY=''
typeset -g _VELM_CONTEXT_CACHE_AT=0
typeset -g _VELM_CONTEXT_FP=''

function _velm_context_fingerprint() {
  _VELM_CONTEXT_FP=''
  (( $+builtins[zstat] )) || return 0
  local dir=$PWD root=$PWD probe=$PWD f p
  local -a mtime
  while :; do
    if [[ -e "$probe/.git" ]]; then
      root=$probe
      break
    fi
    [[ $probe == / || -z $probe ]] && break
    probe=${probe%/*}
    [[ -n $probe ]] || probe=/
  done
  while :; do
    for f in .nvmrc .node-version .python-version .tool-versions .mise.toml mise.toml package.json pyproject.toml go.work go.mod rust-toolchain rust-toolchain.toml Cargo.toml; do
      p="$dir/$f"
      if [[ -e $p ]] && zstat -A mtime +mtime -- "$p" 2>/dev/null; then
        _VELM_CONTEXT_FP+="${p}:${mtime[1]};"
      fi
    done
    [[ $dir == "$root" ]] && break
    dir=${dir%/*}
    [[ -n $dir ]] || dir=/
  done
  if [[ -f "$root/.git/HEAD" ]] && zstat -A mtime +mtime -- "$root/.git/HEAD" 2>/dev/null; then
    _VELM_CONTEXT_FP+=".git/HEAD:${mtime[1]};"
  fi
}

function set_poshcontext() {
  if (( ${#jobstates} > 0 )); then
    export VELM_JOBS="${#jobstates}"
  else
    export VELM_JOBS=''
  fi
  _velm_context_fingerprint
  local key="${PWD}|${PATH}|${VIRTUAL_ENV:-}|${CONDA_PREFIX:-}|${PYENV_VERSION:-}|${RUSTUP_TOOLCHAIN:-}|${GOTOOLCHAIN:-}|${_VELM_CONTEXT_FP}"
  local now=${EPOCHSECONDS:-0}
  local ttl=${VELM_CONTEXT_TTL:-}
  if [[ ! $ttl =~ ^[0-9]+$ ]]; then
    if (( $+builtins[zstat] )); then ttl=60; else ttl=5; fi
  fi
  if [[ $key != $_VELM_CONTEXT_CACHE_KEY || $now -eq 0 || $(( now - _VELM_CONTEXT_CACHE_AT )) -ge $ttl ]]; then
    local native_bin="${VELM_BIN:-$HOME/.local/libexec/velm/velm}"
    local resolver="$HOME/.local/bin/velm-context"
    local record state text
    if [[ ${VELM_BACKEND:-auto} != script && -n $native_bin && -x $native_bin ]]; then
      record="$("$native_bin" context --prompt-record 2>/dev/null)" || record=$'normal\t'
    elif [[ -x $resolver ]]; then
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
    export VELM_PROJECT_CONTEXT=$text
    export VELM_PROJECT_CONTEXT_STATE=$state
    _VELM_CONTEXT_CACHE_KEY=$key
    _VELM_CONTEXT_CACHE_AT=$now
  fi
}

function _velm_render_fallback_prompt() {
  set_poshcontext
  local c_soft="${VELM_COLOR_SOFT:-#a2acb7}"
  local c_muted="${VELM_COLOR_MUTED:-#707c88}"
  local c_accent="${VELM_COLOR_ACCENT:-#7cc4e4}"
  local c_warning="${VELM_COLOR_WARNING:-#d6a85f}"
  local c_danger="${VELM_COLOR_DANGER:-#e07880}"
  local c_text="${VELM_COLOR_TEXT:-#e6ebf0}"
  local host_plain='' host_rich='' marker project project_part='' jobs_plain='' jobs_rich=''
  if [[ -n ${SSH_CONNECTION:-}${SSH_TTY:-} ]]; then
    host_plain='%m  '
    host_rich="%F{${c_soft}}%m%f  "
  fi
  if (( EUID == 0 )); then marker='#'; else marker='❯'; fi
  project=${VELM_PROJECT_CONTEXT:-}
  project=${project//\%/%%}
  if [[ -n $project ]]; then project_part="  $project"; fi
  if [[ -n ${VELM_JOBS:-} ]]; then
    jobs_plain="  &${VELM_JOBS}"
    jobs_rich="  %F{${c_soft}}&${VELM_JOBS}%f"
  fi
  if [[ ${TERM:-} == dumb || -n ${NO_COLOR:-} ]]; then
    PROMPT="${host_plain}%~${project_part}${jobs_plain} │ ${marker} "
    return
  fi
  if [[ -n $project_part ]]; then
    if [[ ${VELM_PROJECT_CONTEXT_STATE:-normal} == warning ]]; then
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

function _velm_enable_fallback_prompt() {
  autoload -Uz add-zsh-hook
  add-zsh-hook precmd _velm_render_fallback_prompt
  _velm_render_fallback_prompt
}

if [[ ${TERM:-} != dumb ]] && (( $+commands[oh-my-posh] )) && [[ -r "$XDG_CONFIG_HOME/oh-my-posh/velm.omp.json" ]]; then
  _velm_omp_cfg="$XDG_CONFIG_HOME/oh-my-posh/velm.omp.json"
  _velm_omp_bin="${commands[oh-my-posh]}"
  _velm_omp_cache_dir="${XDG_CACHE_HOME:-$HOME/.cache}/velm/zsh"
  _velm_omp_cache="$_velm_omp_cache_dir/oh-my-posh.zsh"
  _velm_omp_stamp_file="$_velm_omp_cache_dir/oh-my-posh.stamp"
  _velm_omp_stamp=''
  if (( $+builtins[zstat] )); then
    typeset -a _velm_omp_st
    if zstat -A _velm_omp_st +mtime +size -- "$_velm_omp_bin" 2>/dev/null; then
      _velm_omp_stamp="${_velm_omp_bin}|${_velm_omp_st[1]}|${_velm_omp_st[2]}|${_velm_omp_cfg}"
    fi
    unset _velm_omp_st
  fi
  _velm_omp_loaded=0
  if [[ -n $_velm_omp_stamp && -r $_velm_omp_cache && -r $_velm_omp_stamp_file ]] && [[ "$(<"$_velm_omp_stamp_file")" == "$_velm_omp_stamp" ]]; then
    if source "$_velm_omp_cache" 2>/dev/null; then
      _velm_omp_loaded=1
    fi
  fi
  if (( ! _velm_omp_loaded )); then
    _velm_prompt_init=$(oh-my-posh init zsh --strict --config "$_velm_omp_cfg" --print 2>/dev/null) || _velm_prompt_init=''
    if [[ -n $_velm_prompt_init ]]; then
      if [[ -n $_velm_omp_stamp ]]; then
        mkdir -p "$_velm_omp_cache_dir" 2>/dev/null || true
        if printf '%s
' "$_velm_prompt_init" > "$_velm_omp_cache.tmp.$$" 2>/dev/null && mv -f "$_velm_omp_cache.tmp.$$" "$_velm_omp_cache" 2>/dev/null; then
          printf '%s
' "$_velm_omp_stamp" > "$_velm_omp_stamp_file" 2>/dev/null || true
          source "$_velm_omp_cache" 2>/dev/null && _velm_omp_loaded=1
        fi
      fi
      if (( ! _velm_omp_loaded )); then
        eval "$_velm_prompt_init" && _velm_omp_loaded=1
      fi
    elif _velm_prompt_init=$(oh-my-posh init zsh --strict --config "$_velm_omp_cfg" 2>/dev/null) && [[ -n $_velm_prompt_init ]]; then
      eval "$_velm_prompt_init" && _velm_omp_loaded=1
    fi
  fi
  (( _velm_omp_loaded )) || _velm_enable_fallback_prompt
  unset _velm_omp_cfg _velm_omp_bin _velm_omp_cache_dir _velm_omp_cache _velm_omp_stamp_file _velm_omp_stamp _velm_omp_loaded _velm_prompt_init
else
  _velm_enable_fallback_prompt
fi
