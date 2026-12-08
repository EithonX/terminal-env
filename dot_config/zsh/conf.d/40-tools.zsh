_velm_apply_shell_theme() {
  local base=' --style=minimal --height=~60% --min-height=10+ --layout=reverse --info=inline-right --no-separator --pointer=› --marker=+'
  if [[ -n ${VELM_FZF_OPTS:-} ]]; then
    FZF_DEFAULT_OPTS=${FZF_DEFAULT_OPTS//"$VELM_FZF_OPTS"/}
  fi
  local preview_color=always
  if [[ ${TERM:-} == dumb || -n ${NO_COLOR:-} ]]; then
    export VELM_FZF_OPTS="${base} --no-color"
    preview_color=never
  else
    export VELM_FZF_OPTS="${base} --color=${VELM_FZF_COLOR:-bg+:#151b22,bg:#0a0e13,spinner:#707c88,hl:#7cc4e4,fg:#e6ebf0,header:#707c88,info:#707c88,pointer:#7cc4e4,marker:#7cc4e4,prompt:#7cc4e4,hl+:#7cc4e4,border:#28323d,label:#a2acb7}"
  fi
  export FZF_DEFAULT_OPTS="${FZF_DEFAULT_OPTS:-}${VELM_FZF_OPTS}"

  if [[ -z ${FZF_CTRL_T_OPTS:-} || ${FZF_CTRL_T_OPTS:-} == "${VELM_MANAGED_CTRL_T_OPTS:-}" ]]; then
    export VELM_MANAGED_CTRL_T_OPTS="--preview-window=right,55%,border-left --preview 'if [ -d {} ]; then command eza --tree --level=2 --icons=auto --group-directories-first --color=${preview_color} -- {} 2>/dev/null || command ls -la -- {}; else command bat --style=numbers --color=${preview_color} --line-range=:200 -- {} 2>/dev/null || command head -n 200 -- {}; fi'"
    export FZF_CTRL_T_OPTS="$VELM_MANAGED_CTRL_T_OPTS"
  fi
  if [[ -z ${FZF_ALT_C_OPTS:-} || ${FZF_ALT_C_OPTS:-} == "${VELM_MANAGED_ALT_C_OPTS:-}" ]]; then
    export VELM_MANAGED_ALT_C_OPTS="--preview-window=right,55%,border-left --preview 'command eza --tree --level=2 --icons=auto --group-directories-first --color=${preview_color} -- {} 2>/dev/null || command ls -la -- {}'"
    export FZF_ALT_C_OPTS="$VELM_MANAGED_ALT_C_OPTS"
  fi

  if (( $+commands[delta] )) && [[ -z ${GIT_PAGER:-} || ${GIT_PAGER:-} == "${VELM_MANAGED_GIT_PAGER:-}" ]]; then
    if [[ ${TERM:-} == dumb || -n ${NO_COLOR:-} ]]; then
      export VELM_MANAGED_GIT_PAGER='delta --color-only --no-gitconfig'
    else
      export VELM_MANAGED_GIT_PAGER="${VELM_DELTA_PAGER:-delta --dark --line-numbers --navigate --syntax-theme=ansi --plus-style='syntax #12241c' --plus-emph-style='syntax #1b3b2c' --minus-style='syntax #28161a' --minus-emph-style='syntax #442128' --file-style='#e6ebf0 bold' --file-decoration-style='#28323d ul' --hunk-header-style='file line-number syntax' --hunk-header-decoration-style='#28323d ul' --line-numbers-left-style='#707c88' --line-numbers-right-style='#707c88' --line-numbers-minus-style='#e07880' --line-numbers-plus-style='#8bb594' --line-numbers-zero-style='#707c88'}"
    fi
    export GIT_PAGER="$VELM_MANAGED_GIT_PAGER"
  fi

  if [[ -n ${VELM_BAT_THEME:-} ]]; then
    export BAT_THEME="$VELM_BAT_THEME"
  elif [[ -r "${XDG_CONFIG_HOME:-$HOME/.config}/velm/generated/bat-theme" ]]; then
    export BAT_THEME="$(<"${XDG_CONFIG_HOME:-$HOME/.config}/velm/generated/bat-theme")"
  else
    export BAT_THEME=ansi
  fi

  if (( $+commands[eza] )); then
    export EZA_ICONS_AUTO=1
    export EZA_COLORS="${VELM_EZA_COLORS:-di=1;38;2;124;196;228:ln=38;2;162;172;183:ex=1;38;2;230;235;240:da=38;2;112;124;136:sn=38;2;112;124;136:uu=38;2;214;168;95:gu=38;2;214;168;95:ur=38;2;162;172;183:uw=38;2;214;168;95:ux=1;38;2;230;235;240:gr=38;2;112;124;136:gw=38;2;214;168;95:gx=1;38;2;230;235;240:tr=38;2;230;235;240:tw=38;2;214;168;95:tx=1;38;2;230;235;240:fi=38;2;230;235;240}"
  fi

  if [[ ${TERM:-} != dumb && -z ${NO_COLOR:-} ]]; then
    if [[ -r "${XDG_CONFIG_HOME:-$HOME/.config}/velm/generated/ls-colors" ]]; then
      export LS_COLORS="$(<"${XDG_CONFIG_HOME:-$HOME/.config}/velm/generated/ls-colors")"
    elif [[ -r "${XDG_CACHE_HOME:-$HOME/.cache}/velm/ls-colors" ]]; then
      export LS_COLORS="$(<"${XDG_CACHE_HOME:-$HOME/.cache}/velm/ls-colors")"
    fi
    if (( $+functions[fzf-tab-complete] )); then
      zstyle ':fzf-tab:*' fzf-flags --style=minimal --height=~60% --min-height=10+ --layout=reverse --info=inline-right --no-separator --pointer=› --marker=+ --preview-window=right,55%,border-left --color="${VELM_FZF_COLOR:-bg+:#151b22,bg:#0a0e13,spinner:#707c88,hl:#7cc4e4,fg:#e6ebf0,header:#707c88,info:#707c88,pointer:#7cc4e4,marker:#7cc4e4,prompt:#7cc4e4,hl+:#7cc4e4,border:#28323d,label:#a2acb7}"
    fi
    if (( ${+ZSH_AUTOSUGGEST_HIGHLIGHT_STYLE} )); then
      ZSH_AUTOSUGGEST_HIGHLIGHT_STYLE="fg=${VELM_COLOR_MUTED:-#707c88}"
    fi
    if (( ${+ZSH_HIGHLIGHT_STYLES} )); then
      ZSH_HIGHLIGHT_STYLES[command]="fg=${VELM_COLOR_ACCENT:-#7cc4e4},bold"
      ZSH_HIGHLIGHT_STYLES[builtin]="fg=${VELM_COLOR_ACCENT:-#7cc4e4}"
      ZSH_HIGHLIGHT_STYLES[function]="fg=${VELM_COLOR_ACCENT:-#7cc4e4}"
      ZSH_HIGHLIGHT_STYLES[alias]="fg=${VELM_COLOR_SOFT:-#a2acb7}"
      ZSH_HIGHLIGHT_STYLES[path]="fg=${VELM_COLOR_ACCENT:-#7cc4e4},underline"
      ZSH_HIGHLIGHT_STYLES[single-quoted-argument]="fg=${VELM_COLOR_TEXT:-#e6ebf0}"
      ZSH_HIGHLIGHT_STYLES[double-quoted-argument]="fg=${VELM_COLOR_TEXT:-#e6ebf0}"
      ZSH_HIGHLIGHT_STYLES[comment]="fg=${VELM_COLOR_MUTED:-#707c88}"
      ZSH_HIGHLIGHT_STYLES[redirection]="fg=${VELM_COLOR_MUTED:-#707c88}"
      ZSH_HIGHLIGHT_STYLES[commandseparator]="fg=${VELM_COLOR_MUTED:-#707c88}"
      ZSH_HIGHLIGHT_STYLES[unknown-token]="fg=${VELM_COLOR_DANGER:-#e07880},bold"
    fi
  fi
}

_velm_apply_shell_theme

if (( $+commands[fd] )); then
  [[ -z ${FZF_DEFAULT_COMMAND:-} ]] && export FZF_DEFAULT_COMMAND='fd --type f --strip-cwd-prefix --hidden --follow --exclude .git'
  [[ -z ${FZF_CTRL_T_COMMAND:-} ]] && export FZF_CTRL_T_COMMAND="$FZF_DEFAULT_COMMAND"
  [[ -z ${FZF_ALT_C_COMMAND:-} ]] && export FZF_ALT_C_COMMAND='fd --type d --strip-cwd-prefix --hidden --follow --exclude .git'
fi

if [[ ${TERM:-} != dumb && -r "$XDG_CACHE_HOME/velm/zsh/fzf.zsh" ]]; then
  source "$XDG_CACHE_HOME/velm/zsh/fzf.zsh"
elif [[ ${TERM:-} != dumb ]] && (( $+commands[fzf] )); then
  source <(fzf --zsh 2>/dev/null) || true
fi
if [[ -r "$XDG_CACHE_HOME/velm/zsh/zoxide.zsh" ]]; then
  source "$XDG_CACHE_HOME/velm/zsh/zoxide.zsh"
elif (( $+commands[zoxide] )); then
  eval "$(zoxide init zsh --cmd z)"
fi
if [[ ${VELM_MISE_ACTIVATE:-1} != 0 ]]; then
  if [[ -r "$XDG_CACHE_HOME/velm/zsh/mise.zsh" ]]; then
    source "$XDG_CACHE_HOME/velm/zsh/mise.zsh"
  elif (( $+commands[mise] )); then
    eval "$(mise activate zsh 2>/dev/null)" || true
  fi
fi

if [[ -n ${VELM_BAT_THEME:-} ]]; then
  export BAT_THEME="$VELM_BAT_THEME"
elif [[ -r "${XDG_CONFIG_HOME:-$HOME/.config}/velm/generated/bat-theme" ]]; then
  export BAT_THEME="$(<"${XDG_CONFIG_HOME:-$HOME/.config}/velm/generated/bat-theme")"
else
  export BAT_THEME=ansi
fi
export BAT_STYLE=numbers,changes,header
[[ -z ${LESS:-} ]] && export LESS='-R -F -X'
if [[ ${TERM:-} != dumb && -z ${NO_COLOR:-} && -z ${MANPAGER:-} ]] && (( $+commands[bat] )); then
  export MANPAGER="sh -c 'col -bx | bat -l man -p'"
  export MANROFFOPT='-c'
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
  if [[ ${TERM:-} == dumb || -n ${NO_COLOR:-} ]]; then
    _velm_eza_color=never
  else
    _velm_eza_color=auto
  fi
  alias l="eza --icons=auto --group-directories-first --color=${_velm_eza_color}"
  alias la="eza -a --icons=auto --group-directories-first --color=${_velm_eza_color}"
  alias ll="eza -lah --icons=auto --group-directories-first --git --color=${_velm_eza_color}"
  alias lt="eza --tree --icons=auto --group-directories-first --color=${_velm_eza_color}"
  unset _velm_eza_color
else
  alias l='ls -lah'
  alias la='ls -la'
  alias ll='ls -lah'
fi

_velm_reload_session_theme() {
  local cfg="${XDG_CONFIG_HOME:-$HOME/.config}/velm"
  if [[ -r "$cfg/generated/theme.zsh" ]]; then
    source "$cfg/generated/theme.zsh"
    _velm_apply_shell_theme
  elif [[ -r "$cfg/theme.zsh" ]]; then
    source "$cfg/theme.zsh"
    _velm_apply_shell_theme
  fi
}

velm() {
  local sub=${1:-}
  case "$sub" in
    theme|ws|ssh|ui)
      local dfile='' rc=0 applied_theme=0 kind val
      dfile=$(mktemp -t velm-dir.XXXXXX 2>/dev/null) || dfile=''
      if [[ -n $dfile ]]; then
        VELM_DIRECTIVE_FILE="$dfile" command velm "$@"
        rc=$?
        if (( rc == 0 )) && [[ -s $dfile ]]; then
          while IFS=$'	' read -r kind val; do
            case "$kind" in
              cd) [[ -n $val && -d $val ]] && builtin cd -- "$val" ;;
              reload-theme) _velm_reload_session_theme; applied_theme=1 ;;
              title) [[ -n $val ]] && (( $+functions[_velm_set_title] )) && _velm_set_title "$val" ;;
            esac
          done < "$dfile"
        fi
        rm -f -- "$dfile"
      else
        command velm "$@"
        rc=$?
      fi
      if (( rc == 0 && applied_theme == 0 )) && [[ $sub == theme && ${2:-status} != status && ${2:-} != list && ${2:-} != check && ${2:-} != -h && ${2:-} != --help ]]; then
        _velm_reload_session_theme
      fi
      return $rc
      ;;
    *)
      command velm "$@"
      ;;
  esac
}
