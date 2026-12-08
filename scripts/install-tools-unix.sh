#!/usr/bin/env bash
set -Eeuo pipefail
ROOT=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)
source "$ROOT/scripts/lib/common.sh"
source "$ROOT/versions.env"
PROFILE=${PROFILE:-server}; DRY_RUN=${DRY_RUN:-0}; NO_FONT=${NO_FONT:-0}
OS=$(os_name); ARCH=$(arch_name)
[[ $OS != unsupported && $ARCH != unsupported ]] || die "Unsupported platform $(uname -s)/$(uname -m)"
LOCAL_BIN="$HOME/.local/bin"; ensure_dir "$LOCAL_BIN"

pkg_available(){
  local pm=$1 pkg=$2
  case "$pm" in
    apt) apt-cache show "$pkg" >/dev/null 2>&1 ;;
    dnf) dnf -q list "$pkg" >/dev/null 2>&1 ;;
    pacman) pacman -Si "$pkg" >/dev/null 2>&1 ;;
    zypper) zypper --non-interactive info "$pkg" >/dev/null 2>&1 ;;
    *) return 1 ;;
  esac
}

pkg_install_cmd(){
  local pm=$1
  shift
  local sudo_cmd=()
  if (( EUID != 0 )); then sudo_cmd=(sudo); fi
  case "$pm" in
    apt) run "${sudo_cmd[@]}" env DEBIAN_FRONTEND=noninteractive apt-get install -y "$@" ;;
    dnf) run "${sudo_cmd[@]}" dnf install -y "$@" ;;
    pacman) run "${sudo_cmd[@]}" pacman -S --noconfirm --needed "$@" ;;
    zypper) run "${sudo_cmd[@]}" zypper --non-interactive install -y "$@" ;;
  esac
}

install_system_packages(){
  if [[ $OS == linux ]]; then
    local pm
    pm=$(linux_pkg_manager)
    [[ $pm != unsupported ]] || die "Unsupported Linux package manager. Supported: apt-get, dnf, pacman, zypper."
    local sudo_cmd=()
    if (( EUID != 0 )); then
      have sudo || die "sudo is required to install system packages on Linux. Install prerequisites manually or rerun on a machine with sudo."
      sudo_cmd=(sudo)
    fi

    local required=() optional=()
    case "$pm" in
      apt)
        required=(zsh git curl ca-certificates gnupg jq unzip xz-utils tar)
        [[ $PROFILE != minimal ]] && optional+=(ripgrep bat fd-find eza git-delta vivid btop)
        [[ $PROFILE == workstation ]] && optional+=(lazygit yazi ghostty)
        run "${sudo_cmd[@]}" env DEBIAN_FRONTEND=noninteractive apt-get update
        ;;
      dnf)
        required=(zsh git curl ca-certificates gnupg2 jq unzip xz tar)
        [[ $PROFILE != minimal ]] && optional+=(ripgrep bat fd-find eza git-delta btop)
        [[ $PROFILE == workstation ]] && optional+=(lazygit yazi ghostty)
        ;;
      pacman)
        required=(zsh git curl ca-certificates gnupg jq unzip xz tar)
        [[ $PROFILE != minimal ]] && optional+=(ripgrep bat fd eza git-delta vivid btop)
        [[ $PROFILE == workstation ]] && optional+=(lazygit yazi ghostty)
        run "${sudo_cmd[@]}" pacman -Sy --noconfirm
        ;;
      zypper)
        required=(zsh git curl ca-certificates gpg2 jq unzip xz tar)
        [[ $PROFILE != minimal ]] && optional+=(ripgrep bat fd eza git-delta btop)
        [[ $PROFILE == workstation ]] && optional+=(lazygit yazi ghostty)
        run "${sudo_cmd[@]}" zypper --non-interactive refresh
        ;;
    esac
    [[ $PROFILE == server ]] && optional+=(tmux)

    if [[ $DRY_RUN == 1 ]]; then
      pkg_install_cmd "$pm" "${required[@]}" "${optional[@]}"
      return 0
    fi

    local p missing=()
    for p in "${required[@]}"; do
      pkg_available "$pm" "$p" || missing+=("$p")
    done
    ((${#missing[@]} == 0)) || die "Required $pm packages are unavailable: ${missing[*]}"
    pkg_install_cmd "$pm" "${required[@]}"

    local available=() unavailable=()
    for p in "${optional[@]}"; do
      if pkg_available "$pm" "$p"; then available+=("$p"); else unavailable+=("$p"); fi
    done
    ((${#available[@]} == 0)) || pkg_install_cmd "$pm" "${available[@]}"
    ((${#unavailable[@]} == 0)) || warn "Optional distro packages unavailable here: ${unavailable[*]}. Core shell features do not depend on them."
  else
    if ! have brew && [[ $DRY_RUN == 0 ]]; then
      die "Homebrew is required for macOS provisioning. Install Homebrew once, then rerun this installer."
    fi
    # macOS already ships Zsh as its default shell. Avoid replacing it with a
    # Homebrew Zsh just to run this environment; that also avoids /etc/shells
    # and login-shell drift on fresh Macs.
    local pkgs=(git gnupg jq)
    [[ $PROFILE != minimal ]] && pkgs+=(ripgrep bat fd eza git-delta vivid)
    [[ $PROFILE == server ]] && pkgs+=(tmux)
    run brew install "${pkgs[@]}"
    if [[ $PROFILE == workstation ]]; then
      run brew install lazygit yazi btop || warn "Optional workstation TUIs (lazygit/yazi/btop) could not be installed; shell setup works without them."
      run brew install --cask ghostty || warn "Ghostty installation failed; shell setup can still be used in another terminal."
    fi
  fi
}

install_github_tools(){
  [[ $PROFILE == minimal ]] && return 0
  [[ $DRY_RUN == 1 ]] && { say "Would install pinned Oh My Posh, Atuin, fzf and zoxide releases"; return 0; }
  local tmp; tmp=$(mktemp -d)
  (
    trap 'rm -rf "$tmp"' EXIT
    local omp_asset atuin_asset fzf_asset zoxide_asset
    if [[ $OS == linux ]]; then
      omp_asset="posh-linux-$ARCH"
      if [[ $ARCH == amd64 ]]; then
        atuin_asset="atuin-x86_64-unknown-linux-gnu.tar.gz"
        zoxide_asset="zoxide-${ZOXIDE_VERSION}-x86_64-unknown-linux-musl.tar.gz"
      else
        atuin_asset="atuin-aarch64-unknown-linux-gnu.tar.gz"
        zoxide_asset="zoxide-${ZOXIDE_VERSION}-aarch64-unknown-linux-musl.tar.gz"
      fi
      fzf_asset="fzf-${FZF_VERSION}-linux_${ARCH}.tar.gz"
    else
      omp_asset="posh-darwin-$ARCH"
      if [[ $ARCH == amd64 ]]; then
        atuin_asset="atuin-x86_64-apple-darwin.tar.gz"
        zoxide_asset="zoxide-${ZOXIDE_VERSION}-x86_64-apple-darwin.tar.gz"
      else
        atuin_asset="atuin-aarch64-apple-darwin.tar.gz"
        zoxide_asset="zoxide-${ZOXIDE_VERSION}-aarch64-apple-darwin.tar.gz"
      fi
      fzf_asset="fzf-${FZF_VERSION}-darwin_${ARCH}.tar.gz"
    fi

    if binary_matches_version "$LOCAL_BIN/oh-my-posh" "$OH_MY_POSH_VERSION"; then
      say "Oh My Posh $OH_MY_POSH_VERSION already installed"
    else
      download_release_asset JanDeDobbeleer/oh-my-posh "v$OH_MY_POSH_VERSION" "$omp_asset" "$tmp/omp"
      atomic_install_file "$tmp/omp" "$LOCAL_BIN/oh-my-posh" 0755
    fi
    if binary_matches_version "$LOCAL_BIN/atuin" "$ATUIN_VERSION"; then
      say "Atuin $ATUIN_VERSION already installed"
    else
      download_release_asset atuinsh/atuin "v$ATUIN_VERSION" "$atuin_asset" "$tmp/atuin.tar.gz"
      install_archive_binary "$tmp/atuin.tar.gz" atuin "$LOCAL_BIN/atuin"
    fi
    if binary_matches_version "$LOCAL_BIN/fzf" "$FZF_VERSION"; then
      say "fzf $FZF_VERSION already installed"
    else
      download_release_asset junegunn/fzf "v$FZF_VERSION" "$fzf_asset" "$tmp/fzf.tar.gz"
      install_archive_binary "$tmp/fzf.tar.gz" fzf "$LOCAL_BIN/fzf"
    fi
    if binary_matches_version "$LOCAL_BIN/zoxide" "$ZOXIDE_VERSION"; then
      say "zoxide $ZOXIDE_VERSION already installed"
    else
      download_release_asset ajeetdsouza/zoxide "v$ZOXIDE_VERSION" "$zoxide_asset" "$tmp/zoxide.tar.gz"
      install_archive_binary "$tmp/zoxide.tar.gz" zoxide "$LOCAL_BIN/zoxide"
    fi
  )
}

install_chezmoi(){
  if binary_matches_version "$LOCAL_BIN/chezmoi" "$CHEZMOI_VERSION"; then
    say "chezmoi $CHEZMOI_VERSION already installed"
    return 0
  fi
  if [[ $DRY_RUN == 1 ]]; then say "Would install chezmoi $CHEZMOI_VERSION"; return 0; fi
  local tmp asset
  tmp=$(mktemp -d)
  (
    trap 'rm -rf "$tmp"' EXIT
    asset="chezmoi_${CHEZMOI_VERSION}_${OS}_${ARCH}.tar.gz"
    download_release_asset twpayne/chezmoi "v$CHEZMOI_VERSION" "$asset" "$tmp/chezmoi.tar.gz"
    install_archive_binary "$tmp/chezmoi.tar.gz" chezmoi "$LOCAL_BIN/chezmoi"
  )
}

install_font(){
  [[ $PROFILE == workstation && $NO_FONT == 0 ]] || return 0
  local tmp fontdir archive="Monaspace.tar.xz" state manifest list style member src base ext dest hash existing existing_hash installed_version count missing path
  local members=() current=()
  state="$HOME/.local/state/velm/fonts"
  manifest="$state/current"
  installed_version=$(cat "$state/version" 2>/dev/null || true)
  count=0; missing=0
  if [[ $installed_version == "$NERD_FONTS_VERSION" && -r $manifest ]]; then
    while IFS= read -r path; do
      [[ -n $path ]] || continue
      count=$((count+1))
      [[ -f $path ]] || missing=1
    done < "$manifest"
  fi
  if [[ $installed_version == "$NERD_FONTS_VERSION" && $count -eq 4 && $missing -eq 0 ]]; then
    say "Monaspice Neon Nerd Font $NERD_FONTS_VERSION already installed"
    return 0
  fi
  if [[ $DRY_RUN == 1 ]]; then say "Would install the four Monaspice Neon Nerd Font RIBBI faces for the current user"; return 0; fi
  tmp=$(mktemp -d)
  (
    trap 'rm -rf "$tmp"' EXIT
  download_release_asset ryanoasis/nerd-fonts "v$NERD_FONTS_VERSION" "$archive" "$tmp/$archive"
  list=$(tar -tf "$tmp/$archive")
  for style in Regular Bold Italic BoldItalic; do
    member=$(printf '%s\n' "$list" | awk -F/ -v n="MonaspiceNeNerdFont-${style}.otf" '$NF==n {print; exit}')
    [[ -n $member ]] || member=$(printf '%s\n' "$list" | awk -F/ -v n="MonaspiceNeNerdFont-${style}.ttf" '$NF==n {print; exit}')
    [[ -n $member ]] || die "Monaspace archive is missing Monaspice Neon $style"
    members+=("$member")
  done
  if [[ $OS == darwin ]]; then
    fontdir="$HOME/Library/Fonts"
  else
    fontdir="$HOME/.local/share/fonts"
  fi
  mkdir -p "$fontdir" "$tmp/font" "$state"
  tar -xf "$tmp/$archive" -C "$tmp/font" "${members[@]}"
  for member in "${members[@]}"; do
    src="$tmp/font/$member"; base=${member##*/}; ext=${base##*.}
    hash=$(sha256_file "$src") || die "Could not hash extracted font $base"
    existing="$fontdir/$base"
    if [[ -f $existing ]]; then
      existing_hash=$(sha256_file "$existing" 2>/dev/null || true)
      if [[ $existing_hash == "$hash" ]]; then
        current+=("$existing")
        continue
      fi
    fi
    dest="$fontdir/${base%.*}.velm-${NERD_FONTS_VERSION}.${ext}"
    if [[ ! -f $dest || $(sha256_file "$dest" 2>/dev/null || true) != "$hash" ]]; then
      install -m 0644 "$src" "$dest.new.$$"
      mv -f "$dest.new.$$" "$dest"
    fi
    current+=("$dest")
  done
  : > "$manifest.tmp"
  printf '%s\n' "${current[@]}" > "$manifest.tmp"
  mv -f "$manifest.tmp" "$manifest"
  printf '%s\n' "$NERD_FONTS_VERSION" > "$state/version"
  # Only files with our explicit versioned suffix are ours to garbage-collect.
  shopt -s nullglob
  for old in "$fontdir"/MonaspiceNeNerdFont-*.velm-*.otf "$fontdir"/MonaspiceNeNerdFont-*.velm-*.ttf; do
    local keep=0 c
    for c in "${current[@]}"; do [[ $old == "$c" ]] && { keep=1; break; }; done
    (( keep )) || rm -f -- "$old"
  done
  shopt -u nullglob
  if [[ $OS == linux ]] && have fc-cache; then
    fc-cache -f "$fontdir" >/dev/null 2>&1 || true
  fi
  )
}


install_velm_binary(){
  local dest="$HOME/.local/libexec/velm/velm"
  if [[ -n ${VELM_LOCAL_BIN:-} && -f ${VELM_LOCAL_BIN} ]]; then
    if [[ $DRY_RUN == 1 ]]; then say "Would install native velm binary from $VELM_LOCAL_BIN"; return 0; fi
    mkdir -p "${dest%/*}"
    atomic_install_file "$VELM_LOCAL_BIN" "$dest" 0755
    say "Installed native velm binary from $VELM_LOCAL_BIN"
    return 0
  fi
  local want=${VELM_BIN_VERSION:-}
  [[ -n $want ]] || return 0
  if binary_matches_version "$dest" "$want"; then
    say "velm native binary $want already installed"
    return 0
  fi
  if [[ $DRY_RUN == 1 ]]; then say "Would install native velm binary v$want"; return 0; fi
  mkdir -p "${dest%/*}"
  local tmp asset
  tmp=$(mktemp -d)
  (
    trap 'rm -rf "$tmp"' EXIT
    asset="velm-v${want}-${OS}-${ARCH}.tar.gz"
    download_release_asset EithonX/velm "v${want}" "$asset" "$tmp/$asset"
    install_archive_binary "$tmp/$asset" velm "$dest"
  )
}

install_system_packages
install_github_tools
install_chezmoi
install_velm_binary
install_font

if [[ $DRY_RUN == 0 ]]; then
  compat_state="$(terminal_state_dir)/compat-links"
  compat_links=()
  if ! have bat && have batcat; then
    ln -sfn "$(command -v batcat)" "$LOCAL_BIN/bat"
    compat_links+=("$LOCAL_BIN/bat")
  elif [[ -L "$LOCAL_BIN/bat" && -r $compat_state ]] && grep -Fxq "$LOCAL_BIN/bat" "$compat_state" 2>/dev/null; then
    compat_links+=("$LOCAL_BIN/bat")
  fi
  if ! have fd && have fdfind; then
    ln -sfn "$(command -v fdfind)" "$LOCAL_BIN/fd"
    compat_links+=("$LOCAL_BIN/fd")
  elif [[ -L "$LOCAL_BIN/fd" && -r $compat_state ]] && grep -Fxq "$LOCAL_BIN/fd" "$compat_state" 2>/dev/null; then
    compat_links+=("$LOCAL_BIN/fd")
  fi
  if ((${#compat_links[@]})); then
    mkdir -p "${compat_state%/*}"
    printf '%s\n' "${compat_links[@]}" > "$compat_state.tmp"
    mv -f "$compat_state.tmp" "$compat_state"
  fi
fi
ok "Tool provisioning complete."
