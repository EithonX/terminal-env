# Keep zsh powerful while making ordinary AI-pasted Bash-style commands unsurprising.
setopt INTERACTIVE_COMMENTS
unsetopt NOMATCH
unsetopt BANG_HIST
setopt NO_BEEP
setopt EXTENDED_GLOB
setopt AUTO_CD
setopt AUTO_PUSHD
setopt PUSHD_IGNORE_DUPS
setopt PUSHD_SILENT
setopt COMPLETE_IN_WORD
setopt ALWAYS_TO_END

bindkey -e
# Stop word motion and Ctrl+W at path separators, flags (-), assignments (=), and dots.
WORDCHARS='*_[]~&;!#$%^(){}<>'
