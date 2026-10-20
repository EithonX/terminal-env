if [[ -t 0 && -t 1 ]] && (( $+commands[gpg-connect-agent] )); then
  # Zsh already knows its controlling terminal. Agent startup must not hold up
  # the first prompt, especially over SSH or when a smartcard is unavailable.
  export GPG_TTY=$TTY
  if [[ -n $GPG_TTY ]]; then
    gpg-connect-agent updatestartuptty /bye </dev/null >/dev/null 2>&1 &!
  fi
fi
