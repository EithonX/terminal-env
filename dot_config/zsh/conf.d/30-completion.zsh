# Pinned completion functions are generated during setup; missing files fail open.
[[ -r "$XDG_CACHE_HOME/terminal-env/zsh/fpath.zsh" ]] && source "$XDG_CACHE_HOME/terminal-env/zsh/fpath.zsh"

autoload -Uz compinit
_zcompdump="$XDG_CACHE_HOME/zsh/zcompdump-${ZSH_VERSION}"
mkdir -p "${_zcompdump:h}" 2>/dev/null

# A full compaudit/compinit runs at least once per day. Subsequent shells use the dump.
zmodload -F zsh/stat b:zstat 2>/dev/null || true
zmodload zsh/datetime 2>/dev/null || true
_zcomp_full=1
if [[ -s $_zcompdump ]] && (( $+builtins[zstat] )); then
  typeset -A _zst
  if zstat -H _zst -- "$_zcompdump" 2>/dev/null; then
    (( EPOCHSECONDS - _zst[mtime] < 86400 )) && _zcomp_full=0
  fi
fi
if (( _zcomp_full )); then
  # Ignore insecure completion directories instead of prompting during startup.
  # compinit leaves an unchanged dump's mtime alone, so record a successful audit
  # explicitly; otherwise an old dump triggers a full scan on every new shell.
  if compinit -i -d "$_zcompdump"; then
    [[ -s $_zcompdump ]] && touch -- "$_zcompdump" 2>/dev/null
  fi
else
  compinit -C -d "$_zcompdump"
fi
unset _zcompdump _zcomp_full _zst

zstyle ':completion:*' matcher-list 'm:{a-zA-Z}={A-Za-z}' 'r:|[._-]=* r:|=*' 'l:|=* r:|=*'
zstyle ':completion:*' menu no
zstyle ':completion:*' group-name ''
zstyle ':completion:*' squeeze-slashes true
zstyle ':completion:*' use-cache on
zstyle ':completion:*' cache-path "$XDG_CACHE_HOME/zsh/completion"
zstyle ':completion:*:descriptions' format '%F{#707c88}  %d%f'
zstyle ':completion:*:warnings' format '%F{#707c88}  no matches%f'
[[ -n ${LS_COLORS:-} ]] && zstyle ':completion:*' list-colors ${(s.:.)LS_COLORS}

# fzf-tab decorates real Zsh completion; if absent, Tab remains native completion.
[[ ${TERM:-} != dumb && -r "$XDG_CACHE_HOME/terminal-env/zsh/interactive.zsh" ]] && source "$XDG_CACHE_HOME/terminal-env/zsh/interactive.zsh"
if (( $+functions[fzf-tab-complete] )); then
  zstyle ':fzf-tab:*' switch-group ',' '.'
  _terminal_env_fzf_tab_flags=(--style=minimal --height=~60% --min-height=10+ --layout=reverse --info=inline-right --no-separator --pointer=› --marker=+ --preview-window=right,55%,border-left)
  if [[ -n ${NO_COLOR:-} ]]; then
    _terminal_env_fzf_tab_flags+=(--no-color)
    _te_ft_dir='command eza -la --icons=auto --group-directories-first --color=never -- "$realpath" 2>/dev/null || command ls -la -- "$realpath"'
    _te_ft_file='if [[ -d $realpath ]]; then command eza -la --icons=auto --group-directories-first --color=never -- "$realpath" 2>/dev/null || command ls -la -- "$realpath"; else command bat --style=numbers --color=never --line-range=:200 -- "$realpath" 2>/dev/null || command head -n 200 -- "$realpath" 2>/dev/null; fi'
    _te_ft_git='command git log --oneline --graph --decorate --color=never -n 30 -- "$word" 2>/dev/null || command git diff --color=never -- "$word" 2>/dev/null || true'
  else
    _terminal_env_fzf_tab_flags+=(--color="${TERMINAL_ENV_FZF_COLOR:-bg+:#151b22,bg:#0a0e13,spinner:#707c88,hl:#7cc4e4,fg:#e6ebf0,header:#707c88,info:#707c88,pointer:#7cc4e4,marker:#7cc4e4,prompt:#7cc4e4,hl+:#7cc4e4,border:#28323d,label:#a2acb7}")
    _te_ft_dir='command eza -la --icons=auto --group-directories-first --color=always -- "$realpath" 2>/dev/null || command ls -la --color=always -- "$realpath" 2>/dev/null || CLICOLOR_FORCE=1 command ls -la -- "$realpath"'
    _te_ft_file='if [[ -d $realpath ]]; then command eza -la --icons=auto --group-directories-first --color=always -- "$realpath" 2>/dev/null || command ls -la -- "$realpath"; else command bat --style=numbers --color=always --line-range=:200 -- "$realpath" 2>/dev/null || command head -n 200 -- "$realpath" 2>/dev/null; fi'
    _te_ft_git='command git log --oneline --graph --decorate --color=always -n 30 -- "$word" 2>/dev/null || command git diff --color=always -- "$word" 2>/dev/null || true'
  fi
  zstyle ':fzf-tab:complete:(cd|z|__zoxide_z|ls|eza|l|la|ll|lt):*' fzf-preview "$_te_ft_dir"
  zstyle ':fzf-tab:complete:(cat|bat|less|head|tail|vim|nvim|vi|nano|code):*' fzf-preview "$_te_ft_file"
  zstyle ':fzf-tab:complete:git-(checkout|switch|diff|log|show|merge|rebase):*' fzf-preview "$_te_ft_git"
  zstyle ':fzf-tab:complete:(kill|killall|ps):*' fzf-preview 'command ps -p "$word" -o pid,ppid,user,%cpu,%mem,etime,args 2>/dev/null || true'
  zstyle ':fzf-tab:*' fzf-flags "${_terminal_env_fzf_tab_flags[@]}"
  unset _terminal_env_fzf_tab_flags _te_ft_dir _te_ft_file _te_ft_git
fi
