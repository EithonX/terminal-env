[[ -d "$ZDOTDIR/completions" ]] && fpath=("$ZDOTDIR/completions" $fpath)
[[ -r "$XDG_CACHE_HOME/velm/zsh/fpath.zsh" ]] && source "$XDG_CACHE_HOME/velm/zsh/fpath.zsh"

autoload -Uz compinit
_zcompdump="$XDG_CACHE_HOME/zsh/zcompdump-${ZSH_VERSION}"
mkdir -p "${_zcompdump:h}" 2>/dev/null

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
  # Record a successful audit even when compinit leaves an unchanged dump's mtime alone.
  if compinit -i -d "$_zcompdump"; then
    [[ -s $_zcompdump ]] && touch -- "$_zcompdump" 2>/dev/null
  fi
else
  compinit -C -d "$_zcompdump"
fi
unset _zcompdump _zcomp_full _zst

_velm_comp_muted="${VELM_COLOR_MUTED:-#707c88}"
zstyle ':completion:*' matcher-list 'm:{a-zA-Z}={A-Za-z}' 'r:|[._-]=* r:|=*' 'l:|=* r:|=*'
zstyle ':completion:*' menu no
zstyle ':completion:*' group-name ''
zstyle ':completion:*' squeeze-slashes true
zstyle ':completion:*' use-cache on
zstyle ':completion:*' cache-path "$XDG_CACHE_HOME/zsh/completion"
zstyle ':completion:*:descriptions' format "%F{${_velm_comp_muted}}  %d%f"
zstyle ':completion:*:warnings' format "%F{${_velm_comp_muted}}  no matches%f"
[[ -n ${LS_COLORS:-} ]] && zstyle ':completion:*' list-colors ${(s.:.)LS_COLORS}
unset _velm_comp_muted

[[ ${TERM:-} != dumb && -r "$XDG_CACHE_HOME/velm/zsh/interactive.zsh" ]] && source "$XDG_CACHE_HOME/velm/zsh/interactive.zsh"
if (( $+functions[fzf-tab-complete] )); then
  zstyle ':fzf-tab:*' switch-group ',' '.'
  _velm_fzf_tab_flags=(--style=minimal --height=~60% --min-height=10+ --layout=reverse --info=inline-right --no-separator --pointer=› --marker=+ --preview-window=right,55%,border-left)
  if [[ -n ${NO_COLOR:-} ]]; then
    _velm_fzf_tab_flags+=(--no-color)
    _velm_ft_dir='command eza -la --icons=auto --group-directories-first --color=never -- "$realpath" 2>/dev/null || command ls -la -- "$realpath"'
    _velm_ft_file='if [[ -d $realpath ]]; then command eza -la --icons=auto --group-directories-first --color=never -- "$realpath" 2>/dev/null || command ls -la -- "$realpath"; else command bat --style=numbers --color=never --line-range=:200 -- "$realpath" 2>/dev/null || command head -n 200 -- "$realpath" 2>/dev/null; fi'
    _velm_ft_git='command git log --oneline --graph --decorate --color=never -n 30 -- "$word" 2>/dev/null || command git diff --color=never -- "$word" 2>/dev/null || true'
  else
    _velm_fzf_tab_flags+=(--color="${VELM_FZF_COLOR:-bg+:#151b22,bg:#0a0e13,spinner:#707c88,hl:#7cc4e4,fg:#e6ebf0,header:#707c88,info:#707c88,pointer:#7cc4e4,marker:#7cc4e4,prompt:#7cc4e4,hl+:#7cc4e4,border:#28323d,label:#a2acb7}")
    _velm_ft_dir='command eza -la --icons=auto --group-directories-first --color=always -- "$realpath" 2>/dev/null || command ls -la --color=always -- "$realpath" 2>/dev/null || CLICOLOR_FORCE=1 command ls -la -- "$realpath"'
    _velm_ft_file='if [[ -d $realpath ]]; then command eza -la --icons=auto --group-directories-first --color=always -- "$realpath" 2>/dev/null || command ls -la -- "$realpath"; else command bat --style=numbers --color=always --line-range=:200 -- "$realpath" 2>/dev/null || command head -n 200 -- "$realpath" 2>/dev/null; fi'
    _velm_ft_git='command git log --oneline --graph --decorate --color=always -n 30 -- "$word" 2>/dev/null || command git diff --color=always -- "$word" 2>/dev/null || true'
  fi
  zstyle ':fzf-tab:complete:(cd|z|__zoxide_z|ls|eza|l|la|ll|lt):*' fzf-preview "$_velm_ft_dir"
  zstyle ':fzf-tab:complete:(cat|bat|less|head|tail|vim|nvim|vi|nano|code):*' fzf-preview "$_velm_ft_file"
  zstyle ':fzf-tab:complete:git-(checkout|switch|diff|log|show|merge|rebase):*' fzf-preview "$_velm_ft_git"
  zstyle ':fzf-tab:complete:(kill|killall|ps):*' fzf-preview 'command ps -p "$word" -o pid,ppid,user,%cpu,%mem,etime,args 2>/dev/null || true'
  zstyle ':fzf-tab:*' fzf-flags "${_velm_fzf_tab_flags[@]}"
  unset _velm_fzf_tab_flags _velm_ft_dir _velm_ft_file _velm_ft_git
fi
