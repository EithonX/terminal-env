_velm_title_folder() {
  if [[ $PWD == "$HOME" ]]; then
    printf '~'
  elif [[ $PWD == / ]]; then
    printf '/'
  else
    printf '%s' "${PWD##*/}"
  fi
}

_velm_set_title() {
  [[ -t 1 && ${TERM:-} != dumb ]] || return 0
  local title=${1-}
  title=${title//$'\033'/}
  title=${title//[$'\x00'-$'\x1f'$'\x7f']/ }
  printf '\033]0;%s\007' "$title"
}

_velm_emit_osc7() {
  [[ -t 1 && ${TERM:-} != dumb && -z ${TMUX:-} ]] || return 0
  local LC_ALL=C dir=$PWD encoded='' i ch hex
  for (( i = 1; i <= ${#dir}; i++ )); do
    ch=${dir[i]}
    case "$ch" in
      [A-Za-z0-9._~/-]) encoded+=$ch ;;
      *) printf -v hex '%%%02X' "'$ch"; encoded+=$hex ;;
    esac
  done
  printf '\033]7;file://%s%s\007' "${HOST:-localhost}" "$encoded"
}

_velm_idle_title() {
  local folder title
  folder=$(_velm_title_folder)
  if [[ -n ${SSH_CONNECTION:-}${SSH_TTY:-} ]]; then
    title="${HOST%%.*} · ${folder}"
  else
    title="$folder"
  fi
  (( EUID == 0 )) && title+=" · root"
  printf '%s' "$title"
}

_velm_command_title() {
  local raw=${1-}
  [[ -n $raw && $raw != [[:space:]]* ]] || return 0
  local -a words
  words=(${(z)raw})
  local idx=1 n=${#words} cmd='' w=''
  while (( idx <= n )); do
    w=${words[idx]}
    if [[ $w == [A-Za-z_][A-Za-z0-9_]*=* ]]; then
      idx=$((idx+1)); continue
    fi
    case "$w" in
      sudo|env|command|builtin|exec|time|noglob)
        idx=$((idx+1))
        while (( idx <= n )) && [[ ${words[idx]} == -* ]]; do
          if [[ ${words[idx]} == -- ]]; then
            idx=$((idx+1))
            break
          fi
          [[ ${words[idx]} == -[ugCp] ]] && idx=$((idx+1))
          idx=$((idx+1))
        done
        continue ;;
    esac
    cmd=${w##*/}
    break
  done
  [[ -n $cmd ]] || return 0
  case "$cmd" in
    cd|z|zi|..|...|....|clear|cls|exit|logout|fg|bg|jobs) return 0 ;;
  esac

  local folder
  folder=$(_velm_title_folder)
  if [[ $cmd == ssh || $cmd == mosh ]]; then
    local i=$((idx+1)) target='' arg
    while (( i <= n )); do
      arg=${words[i]}
      case "$arg" in
        --) i=$((i+1)); (( i <= n )) && target=${words[i]}; break ;;
        -[bcDEeFIiJLlmOopQRSWw]) i=$((i+2)); continue ;;
        -*) i=$((i+1)); continue ;;
        *) target=$arg; break ;;
      esac
    done
    if [[ -n $target ]]; then
      target=${target##*@}
      target=${target%%:*}
      printf '%s · %s' "$cmd" "$target"
      return 0
    fi
  fi

  [[ $cmd == yy ]] && cmd='yazi'
  printf '%s · %s' "$cmd" "$folder"
}

_velm_title_precmd() {
  _velm_set_title "$(_velm_idle_title)"
  _velm_emit_osc7
}

_velm_title_preexec() {
  local title
  title=$(_velm_command_title "${1-}")
  [[ -n $title ]] && _velm_set_title "$title"
}

if [[ -t 1 && ${TERM:-} != dumb ]]; then
  autoload -Uz add-zsh-hook
  add-zsh-hook precmd _velm_title_precmd
  add-zsh-hook preexec _velm_title_preexec
fi
