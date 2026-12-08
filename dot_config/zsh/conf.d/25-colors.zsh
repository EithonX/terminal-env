if [[ ${TERM:-} == dumb || -n ${NO_COLOR:-} ]]; then
  unset LS_COLORS
elif [[ -r "$XDG_CONFIG_HOME/velm/generated/ls-colors" ]]; then
  export LS_COLORS="$(<"$XDG_CONFIG_HOME/velm/generated/ls-colors")"
elif [[ -r "$XDG_CACHE_HOME/velm/ls-colors" ]]; then
  export LS_COLORS="$(<"$XDG_CACHE_HOME/velm/ls-colors")"
elif (( $+commands[vivid] )); then
  export LS_COLORS="$(vivid generate velm 2>/dev/null || vivid generate ansi 2>/dev/null)"
elif (( $+commands[dircolors] )); then
  eval "$(dircolors -b 2>/dev/null)"
fi
