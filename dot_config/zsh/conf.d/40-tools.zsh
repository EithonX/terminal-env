# Shared visual language for fuzzy search and interactive file listings.
_fzf_terminal_env_base=' --style=minimal --height=~60% --min-height=10+ --layout=reverse --info=inline-right --no-separator --pointer=› --marker=+'
# Nested shells inherit these exported options. Replace our previous contribution
# so repeated shells/reloads preserve user options without growing the value.
if [[ -n ${TERMINAL_ENV_FZF_OPTS:-} ]]; then
  FZF_DEFAULT_OPTS=${FZF_DEFAULT_OPTS//"$TERMINAL_ENV_FZF_OPTS"/}
fi
if [[ ${TERM:-} == dumb || -n ${NO_COLOR:-} ]]; then
  export TERMINAL_ENV_FZF_OPTS="${_fzf_terminal_env_base} --no-color"
  _te_fzf_preview_color=never
else
  export TERMINAL_ENV_FZF_OPTS="${_fzf_terminal_env_base} --color=${TERMINAL_ENV_FZF_COLOR:-bg+:#151b22,bg:#0a0e13,spinner:#707c88,hl:#7cc4e4,fg:#e6ebf0,header:#707c88,info:#707c88,pointer:#7cc4e4,marker:#7cc4e4,prompt:#7cc4e4,hl+:#7cc4e4,border:#28323d,label:#a2acb7}"
  _te_fzf_preview_color=always
fi
export FZF_DEFAULT_OPTS="${FZF_DEFAULT_OPTS:-}${TERMINAL_ENV_FZF_OPTS}"
unset _fzf_terminal_env_base

if (( $+commands[fd] )); then
  [[ -z ${FZF_DEFAULT_COMMAND:-} ]] && export FZF_DEFAULT_COMMAND='fd --type f --strip-cwd-prefix --hidden --follow --exclude .git'
  [[ -z ${FZF_CTRL_T_COMMAND:-} ]] && export FZF_CTRL_T_COMMAND="$FZF_DEFAULT_COMMAND"
  [[ -z ${FZF_ALT_C_COMMAND:-} ]] && export FZF_ALT_C_COMMAND='fd --type d --strip-cwd-prefix --hidden --follow --exclude .git'
fi
if [[ -z ${FZF_CTRL_T_OPTS:-} ]]; then
  export FZF_CTRL_T_OPTS="--preview-window=right,55%,border-left --preview 'if [ -d {} ]; then command eza --tree --level=2 --icons=auto --group-directories-first --color=${_te_fzf_preview_color} -- {} 2>/dev/null || command ls -la -- {}; else command bat --style=numbers --color=${_te_fzf_preview_color} --line-range=:200 -- {} 2>/dev/null || command head -n 200 -- {}; fi'"
fi
if [[ -z ${FZF_ALT_C_OPTS:-} ]]; then
  export FZF_ALT_C_OPTS="--preview-window=right,55%,border-left --preview 'command eza --tree --level=2 --icons=auto --group-directories-first --color=${_te_fzf_preview_color} -- {} 2>/dev/null || command ls -la -- {}'"
fi
unset _te_fzf_preview_color

if [[ ${TERM:-} != dumb && -r "$XDG_CACHE_HOME/terminal-env/zsh/fzf.zsh" ]]; then
  source "$XDG_CACHE_HOME/terminal-env/zsh/fzf.zsh"
elif [[ ${TERM:-} != dumb ]] && (( $+commands[fzf] )); then
  source <(fzf --zsh 2>/dev/null) || true
fi
if [[ -r "$XDG_CACHE_HOME/terminal-env/zsh/zoxide.zsh" ]]; then
  source "$XDG_CACHE_HOME/terminal-env/zsh/zoxide.zsh"
elif (( $+commands[zoxide] )); then
  eval "$(zoxide init zsh --cmd z)"
fi
if [[ ${TERMINAL_ENV_MISE_ACTIVATE:-1} != 0 ]]; then
  if [[ -r "$XDG_CACHE_HOME/terminal-env/zsh/mise.zsh" ]]; then
    source "$XDG_CACHE_HOME/terminal-env/zsh/mise.zsh"
  elif (( $+commands[mise] )); then
    eval "$(mise activate zsh 2>/dev/null)" || true
  fi
fi
export BAT_THEME=ansi
export BAT_STYLE=numbers,changes,header
[[ -z ${LESS:-} ]] && export LESS='-R -F -X'
if [[ ${TERM:-} != dumb && -z ${NO_COLOR:-} && -z ${MANPAGER:-} ]] && (( $+commands[bat] )); then
  export MANPAGER="sh -c 'col -bx | bat -l man -p'"
  export MANROFFOPT='-c'
fi
if (( $+commands[delta] )) && [[ -z ${GIT_PAGER:-} ]]; then
  if [[ ${TERM:-} == dumb || -n ${NO_COLOR:-} ]]; then
    export GIT_PAGER='delta --color-only --no-gitconfig'
  else
    export GIT_PAGER="${TERMINAL_ENV_DELTA_PAGER:-delta --dark --line-numbers --navigate --syntax-theme=ansi --plus-style='syntax #12241c' --plus-emph-style='syntax #1b3b2c' --minus-style='syntax #28161a' --minus-emph-style='syntax #442128' --file-style='#e6ebf0 bold' --file-decoration-style='#28323d ul' --hunk-header-style='file line-number syntax' --hunk-header-decoration-style='#28323d ul' --line-numbers-left-style='#707c88' --line-numbers-right-style='#707c88' --line-numbers-minus-style='#e07880' --line-numbers-plus-style='#8bb594' --line-numbers-zero-style='#707c88'}"
  fi
fi

if [[ ${TERM:-} != dumb && -z ${NO_COLOR:-} ]]; then
  if [[ $OSTYPE == darwin* ]]; then
    export CLICOLOR=1
    alias ls='ls -G'
  else
    alias ls='ls --color=auto'
  fi
  (( $+commands[grep] )) && alias grep='grep --color=auto'
fi

mkcd() { [[ $# == 1 ]] || { print -u2 'usage: mkcd <directory>'; return 2; }; mkdir -p -- "$1" && cd -- "$1"; }
if (( $+commands[lazygit] )) && [[ -z ${LG_CONFIG_FILE:-} && -r "${XDG_CONFIG_HOME:-$HOME/.config}/lazygit/config.yml" ]]; then
  export LG_CONFIG_FILE="${XDG_CONFIG_HOME:-$HOME/.config}/lazygit/config.yml"
fi
if (( $+commands[yazi] )); then
  [[ -z ${YAZI_CONFIG_HOME:-} ]] && export YAZI_CONFIG_HOME="${XDG_CONFIG_HOME:-$HOME/.config}/yazi"
  yy() {
    local tmp cwd
    tmp="$(mktemp -t "yazi-cwd.XXXXXX")" || return 1
    command yazi "$@" --cwd-file="$tmp"
    if cwd="$(command cat -- "$tmp" 2>/dev/null)" && [[ -n $cwd && $cwd != "$PWD" ]]; then
      builtin cd -- "$cwd"
    fi
    rm -f -- "$tmp"
  }
fi
alias ..='cd ..'
alias ...='cd ../..'
alias ....='cd ../../..'

if (( $+commands[eza] )); then
  export EZA_ICONS_AUTO=1
  export EZA_COLORS="${TERMINAL_ENV_EZA_COLORS:-di=1;38;2;124;196;228:ln=38;2;162;172;183:ex=1;38;2;230;235;240:da=38;2;112;124;136:sn=38;2;112;124;136:uu=38;2;214;168;95:gu=38;2;214;168;95:ur=38;2;162;172;183:uw=38;2;214;168;95:ux=1;38;2;230;235;240:gr=38;2;112;124;136:gw=38;2;214;168;95:gx=1;38;2;230;235;240:tr=38;2;230;235;240:tw=38;2;214;168;95:tx=1;38;2;230;235;240:fi=38;2;230;235;240}"
  if [[ ${TERM:-} == dumb || -n ${NO_COLOR:-} ]]; then
    _terminal_env_eza_color=never
  else
    _terminal_env_eza_color=auto
  fi
  alias l="eza --icons=auto --group-directories-first --color=${_terminal_env_eza_color}"
  alias la="eza -a --icons=auto --group-directories-first --color=${_terminal_env_eza_color}"
  alias ll="eza -lah --icons=auto --group-directories-first --git --color=${_terminal_env_eza_color}"
  alias lt="eza --tree --icons=auto --group-directories-first --color=${_terminal_env_eza_color}"
  unset _terminal_env_eza_color
else
  alias l='ls -lah'
  alias la='ls -la'
  alias ll='ls -lah'
fi
