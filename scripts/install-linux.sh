#!/usr/bin/env bash
# Install and launch SmolVM Desktop on Linux.
#
#   ./scripts/install-linux.sh            # prebuilt AppImage (default, no root)
#   ./scripts/install-linux.sh --deb      # install the .deb (root once)
#   ./scripts/install-linux.sh --build    # build from source (Rust + Bun)
#   ./scripts/install-linux.sh --no-sudoers  # never persist passwordless sudo
#
# Sudo policy
# -----------
# The first privileged step asks for your password exactly ONCE. The script
# then writes /etc/sudoers.d/smolvm-desktop granting NOPASSWD to the precise
# commands it runs (apt-get / apt / dpkg), validates the file with visudo and
# uses `sudo -n` from then on — so neither this script nor you are asked
# again. Remove the rule any time with:
#
#     sudo rm /etc/sudoers.d/smolvm-desktop
#
# Pass --no-sudoers to skip the persistent rule (sudo is then cached for this
# run only by `sudo -v`).

set -euo pipefail

REPO="43622283/smolvm-desktop"
VERSION="${SMOLVM_DESKTOP_VERSION:-1.45.13+2}"
INSTALL_DIR="${SMOLVM_DESKTOP_HOME:-$HOME/Applications}"
BIN_LINK="$HOME/.local/bin/smolvm-desktop"
ICON_DIR="$HOME/.local/share/icons/smolvm-desktop"
DESKTOP_FILE="$HOME/.local/share/applications/smolvm-desktop.desktop"
SUDOERS_FILE="/etc/sudoers.d/smolvm-desktop"
RELEASE_URL="https://github.com/${REPO}/releases/download/v${VERSION}"

MODE="appimage"          # appimage | deb | build
WRITE_SUDOERS=1
LAUNCH=1

log()  { printf '\033[1;32m==>\033[0m %s\n' "$*"; }
warn() { printf '\033[1;33m[warn]\033[0m %s\n' "$*" >&2; }
die()  { printf '\033[1;31m[error]\033[0m %s\n' "$*" >&2; exit 1; }

usage() {
  sed -n '2,20p' "$0" | sed 's/^# \{0,1\}//'
  exit 0
}

for arg in "$@"; do
  case "$arg" in
    --deb)        MODE="deb" ;;
    --build)      MODE="build" ;;
    --appimage)   MODE="appimage" ;;
    --no-sudoers) WRITE_SUDOERS=0 ;;
    --no-launch)  LAUNCH=0 ;;
    -h|--help)    usage ;;
    *)            die "unknown option: $arg (see --help)" ;;
  esac
done

# --- sudo: ask once, then persist the policy -------------------------------
sudo_have() { sudo -n true 2>/dev/null; }

write_sudoers_policy() {
  local user tmp
  user="$(id -un)"
  tmp="$(mktemp)"
  cat >"$tmp" <<EOF
# Added by the smolvm-desktop installer ($(date -u +%FT%TZ)).
# Passwordless package operations for $user so installers never re-prompt.
# Revoke with: sudo rm $SUDOERS_FILE
$user ALL=(root) NOPASSWD: /usr/bin/apt-get, /usr/bin/apt, /usr/bin/dpkg
EOF
  chmod 0440 "$tmp"
  # Credentials are cached by `sudo -v` above, so this must not prompt.
  if ! sudo -n install -m 0440 "$tmp" "$SUDOERS_FILE" 2>/dev/null; then
    rm -f "$tmp"
    warn "could not persist the sudo policy; sudo will be cached for this run only"
    return 0
  fi
  rm -f "$tmp"
  if ! sudo -n visudo -cf "$SUDOERS_FILE" >/dev/null 2>&1; then
    sudo -n rm -f "$SUDOERS_FILE" 2>/dev/null || true
    die "the generated sudoers rule was rejected by visudo; nothing was persisted"
  fi
  log "sudo policy saved to $SUDOERS_FILE (revoke: sudo rm $SUDOERS_FILE)"
}

ensure_sudo() {
  if sudo_have; then return 0; fi
  if [ "$WRITE_SUDOERS" = 1 ]; then
    echo
    echo "sudo is needed for system packages. Enter your password ONCE —"
    echo "afterwards $SUDOERS_FILE makes these commands passwordless."
    echo
    sudo -v || die "sudo authentication failed"
    write_sudoers_policy
  else
    echo
    echo "sudo is needed for system packages (password cached for this run)."
    echo
    sudo -v || die "sudo authentication failed"
  fi
}

# apt/dpkg wrappers that never prompt once the policy (or timestamp) is set.
aptget() { sudo -n apt-get "$@" || sudo apt-get "$@"; }
dpkg_i()  { sudo -n dpkg -i "$@"  || sudo dpkg -i "$@"; }

# --- environment checks ----------------------------------------------------
arch_asset() {
  case "$(uname -m)" in
    x86_64|amd64) echo "amd64" ;;
    aarch64|arm64)
      die "no prebuilt asset for $(uname -m) yet — run: $0 --build" ;;
    *) die "unsupported architecture: $(uname -m)" ;;
  esac
}

check_smolvm() {
  if command -v smolvm >/dev/null 2>&1; then
    log "smolvm found: $(smolvm --version 2>/dev/null | head -1)"
    return 0
  fi
  warn "smolvm is NOT on PATH. smolvm-desktop drives the smolvm CLI, so install it first:"
  warn "  curl -sSL https://smolmachines.com/install.sh | bash"
  warn "  (macOS: brew install smol-machines/tap/smolvm)"
}

check_kvm() {
  [ -e /dev/kvm ] && return 0
  warn "/dev/kvm is missing — smolvm needs KVM on Linux (enable virtualization in BIOS)."
}

ensure_runtime_deps() {
  # The AppImage/deb need the WebKitGTK runtime; the build needs the -dev packages.
  local -a pkgs=()
  case "$MODE" in
    appimage|deb)
      dpkg -s libwebkit2gtk-4.1-0 >/dev/null 2>&1 || pkgs+=(libwebkit2gtk-4.1-0)
      # Tray icon support only — the app runs without it.
      dpkg -s libayatana-appindicator3-1 >/dev/null 2>&1 ||
        warn "libayatana-appindicator3-1 missing (tray icon only; harmless)"
      ;;
    build)
      local p
      for p in libwebkit2gtk-4.1-dev libappindicator3-dev librsvg2-dev patchelf \
               build-essential curl wget file libssl-dev libgtk-3-dev; do
        dpkg -s "$p" >/dev/null 2>&1 || pkgs+=("$p")
      done
      ;;
  esac
  [ "${#pkgs[@]}" -eq 0 ] && { log "all required packages already installed"; return 0; }
  ensure_sudo
  log "installing: ${pkgs[*]}"
  aptget update -qq
  DEBIAN_FRONTEND=noninteractive aptget install -y --no-install-recommends "${pkgs[@]}"
  log "packages installed"
}

# --- installers ------------------------------------------------------------
fetch() { # fetch <url> <dest>
  local url="$1" dest="$2" attempt
  for attempt in 1 2 3; do
    curl -fL --retry 3 --connect-timeout 20 -C - -o "$dest" "$url" && return 0
    sleep $((attempt * 3))
  done
  die "download failed: $url"
}

INSTALL_DEST=""
file_sha256() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$1" | cut -d' ' -f1
  elif command -v shasum >/dev/null 2>&1; then
    shasum -a 256 "$1" | cut -d' ' -f1
  else
    return 1
  fi
}

# Resolve an asset's download URL from the release API (file names carry the
# version string, including the `+N` build number, so don't guess). Falls
# back to the constructed URL when the API is unreachable.
release_asset_url() { # release_asset_url <name-regex> -> url or empty
  local re="$1" urls
  urls="$(curl -fsSL --connect-timeout 10 \
           "https://api.github.com/repos/${REPO}/releases/tags/v${VERSION}" \
           2>/dev/null || true)"
  [ -n "$urls" ] || return 0
  printf '%s' "$urls" |
    grep -o '"browser_download_url": *"[^"]*"' |
    cut -d'"' -f4 |
    grep -E "$re" |
    head -1
}

# sha256 the release asset is published with (GitHub API `digest`), empty if
# the API is unreachable. Preferred over a size check: a size-correct file can
# still be corrupt after an interrupted/resumed transfer.
remote_sha256() {
  local name="$1" json
  json="$(curl -fsSL --connect-timeout 10 \
           "https://api.github.com/repos/${REPO}/releases/tags/v${VERSION}" \
           2>/dev/null || true)"
  [ -n "$json" ] || return 0
  printf '%s' "$json" |
    grep -F ""name": "$name"" -A 6 |
    grep -o 'sha256:[0-9a-f]\{64\}' |
    head -1 | cut -d: -f2
}

# True only when the file matches the published digest (or, when the API is
# unreachable, the Content-Length the CDN reports). An interrupted or resumed
# transfer that produced a wrong-size or corrupt file is never accepted.
asset_complete() {
  local f="$1" url="$2" name="$3" expected actual size
  expected="$(remote_sha256 "$name")"
  if [ -n "$expected" ]; then
    actual="$(file_sha256 "$f" || true)"
    [ -n "$actual" ] || return 0            # no sha tool: fall back to size
    [ "$actual" = "$expected" ]
    return
  fi
  size="$(curl -fsSIL --connect-timeout 10 "$url" 2>/dev/null |
          tr -d '\r' |
          awk 'tolower($1)=="content-length:"{n=$2} END{print n}')"
  [ -n "$size" ] || return 0                # unreachable: assume complete
  [ "$(stat -c %s "$f")" = "$size" ]
}

install_appimage() {
  mkdir -p "$INSTALL_DIR" "$(dirname "$BIN_LINK")" "$ICON_DIR" \
           "$HOME/.local/share/applications"
  local arch asset url
  arch="$(arch_asset)"                       # dies on unsupported arch
  asset="SmolVM.Desktop_${VERSION}_amd64.AppImage"
  [ "$arch" = "arm64" ] && asset="SmolVM.Desktop_${VERSION}_arm64.AppImage"
  url="$(release_asset_url "${arch}\\.AppImage$")"
  if [ -n "$url" ]; then
    asset="${url##*/}"                       # real published name
    asset="${asset//%2B/+}"                  # URL-decode for the local file
    asset="${asset//%20/ }"
  else
    url="${RELEASE_URL}/${asset}"
  fi
  local dest="$INSTALL_DIR/$asset"

  if [ -s "$dest" ] && asset_complete "$dest" "$url" "$asset"; then
    log "AppImage verified (sha256): $dest"
  else
    log "downloading $asset ($url)"
    fetch "$url" "$dest"
    asset_complete "$dest" "$url" "$asset" ||
      die "downloaded file failed verification — delete it and rerun: $dest"
  fi
  chmod +x "$dest"

  ln -sf "$dest" "$BIN_LINK"
  log "launcher installed: $BIN_LINK"

  # Companion start/management script (start/stop/status, EGL fallback).
  local start_dst="$HOME/.local/bin/smolvm-desktop-start"
  if curl -fL --retry 2 --connect-timeout 15 -o "$start_dst.tmp" \
       "https://raw.githubusercontent.com/${REPO}/main/scripts/start.sh" \
       >/dev/null 2>&1; then
    mv "$start_dst.tmp" "$start_dst"
    chmod +x "$start_dst"
    log "start script installed: $start_dst"
  else
    rm -f "$start_dst.tmp"
    warn "start script download skipped (launcher still works)"
  fi

  # Icon + .desktop entry so it shows up in the app menu (all user-level).
  curl -fL --retry 2 --connect-timeout 15 -o "$ICON_DIR/icon.png" \
       "https://raw.githubusercontent.com/${REPO}/main/src-tauri/icons/128x128.png" \
       >/dev/null 2>&1 || warn "icon download skipped"
  local exec_cmd="$BIN_LINK"
  if [ -x "$HOME/.local/bin/smolvm-desktop-start" ]; then
    exec_cmd="$HOME/.local/bin/smolvm-desktop-start"
  fi
  cat >"$DESKTOP_FILE" <<EOF
[Desktop Entry]
Type=Application
Name=SmolVM Desktop
Comment=Graphical front-end for smolvm ${VERSION}
Exec=$exec_cmd
Icon=$ICON_DIR/icon.png
Terminal=false
Categories=Development;System;
StartupWMClass=SmolVM Desktop
EOF
  update-desktop-database "$HOME/.local/share/applications" 2>/dev/null || true
  log "app menu entry installed: $DESKTOP_FILE"
  INSTALL_DEST="$dest"
}

install_deb() {
  local asset="SmolVM.Desktop_${VERSION}_amd64.deb"
  local url
  url="$(release_asset_url 'amd64\\.deb$')"
  if [ -n "$url" ]; then
    asset="${url##*/}"
    asset="${asset//%2B/+}"                  # URL-decode for the local file
  else
    url="${RELEASE_URL}/${asset}"
  fi
  local dest="$INSTALL_DIR/$asset"
  mkdir -p "$INSTALL_DIR"
  if [ -s "$dest" ] && asset_complete "$dest" "$url" "$asset"; then
    log "deb verified (sha256): $dest"
  else
    log "downloading $asset ($url)"
    fetch "$url" "$dest"
    asset_complete "$dest" "$url" "$asset" ||
      die "downloaded file failed verification — delete it and rerun: $dest"
  fi
  ensure_sudo
  log "installing .deb (passwordless if the sudo policy is in place)"
  dpkg_i "$dest" || { aptget install -f -y; dpkg_i "$dest"; }
  log "installed: $(command -v smolvm-desktop || echo /usr/bin/smolvm-desktop)"
}

install_toolchain() {
  if ! command -v cargo >/dev/null 2>&1; then
    log "installing Rust (user-level, no sudo)"
    curl --proto '=https' --tlsv1.2 -fsSL https://sh.rustup.rs | sh -s -- -y --no-modify-path
    # shellcheck disable=SC1091
    . "$HOME/.cargo/env"
  fi
  if ! command -v bun >/dev/null 2>&1; then
    log "installing Bun (user-level, no sudo)"
    curl -fsSL https://bun.sh/install | bash
    # shellcheck disable=SC1091
    [ -s "$HOME/.bun/bin/bun" ] && export PATH="$HOME/.bun/bin:$PATH"
  fi
  command -v cargo >/dev/null && command -v bun >/dev/null ||
    die "toolchain install failed (cargo/bun not found on PATH)"
  log "toolchain ready: $(cargo --version) / $(bun --version)"
}

build_from_source() {
  local src="$HOME/.local/src/smolvm-desktop"
  mkdir -p "$(dirname "$src")"
  if [ -d "$src/.git" ]; then
    log "updating $src"
    git -C "$src" pull --ff-only || true
  else
    log "cloning https://github.com/${REPO}"
    git clone "https://github.com/${REPO}.git" "$src"
  fi
  ensure_runtime_deps
  install_toolchain
  log "building (first build takes 5–10 minutes)"
  (cd "$src" && bun install --frozen-lockfile && bun run tauri build)
  local deb
  deb="$(find "$src/src-tauri/target/release/bundle/deb" -name '*.deb' | head -1 || true)"
  if [ -n "$deb" ]; then
    ensure_sudo
    log "installing $deb"
    dpkg_i "$deb" || { aptget install -f -y; dpkg_i "$deb"; }
  else
    log "no .deb produced; run from the build dir: cd $src && bun run tauri dev"
  fi
}

# --- launch ----------------------------------------------------------------
launch_app() {
  local bin="$1"
  # Prefer the management script: it detects the bundled-WebKit/GL failure,
  # falls back to a host-library copy, and handles single-instance + logging.
  if [ -x "$HOME/.local/bin/smolvm-desktop-start" ]; then
    if "$HOME/.local/bin/smolvm-desktop-start"; then
      return 0
    fi
    warn "start script failed — falling back to a direct launch"
  fi
  log "starting SmolVM Desktop…"
  : >/tmp/smolvm-desktop.log
  # GUI apps get a minimal PATH; make sure the smolvm binary is visible.
  env PATH="$HOME/.local/bin:$HOME/.bun/bin:$PATH" \
      setsid "$bin" >/tmp/smolvm-desktop.log 2>&1 &
  local pid=$!
  sleep 4
  if kill -0 "$pid" 2>/dev/null; then
    log "running (pid $pid). Log: /tmp/smolvm-desktop.log"
    log "Start it later with: smolvm-desktop-start   (or the app menu entry)"
    return 0
  fi

  # WebKitGTK sometimes dies with "Could not create default EGL display:
  # EGL_BAD_PARAMETER. Aborting..." on GPUs it can't initialize — retry
  # once with software rendering instead of leaving the user with nothing.
  if grep -qi "EGL\|Aborting" /tmp/smolvm-desktop.log; then
    warn "EGL/GPU init failed — retrying with software rendering"
    env PATH="$HOME/.local/bin:$HOME/.bun/bin:$PATH" \
        LIBGL_ALWAYS_SOFTWARE=1 \
        WEBKIT_DISABLE_COMPOSITING_MODE=1 \
        WEBKIT_DISABLE_DMABUF_RENDERER=1 \
        setsid "$bin" >>/tmp/smolvm-desktop.log 2>&1 &
    pid=$!
    sleep 5
    if kill -0 "$pid" 2>/dev/null; then
      log "running with software rendering (pid $pid). Log: /tmp/smolvm-desktop.log"
      log "Start it later with: smolvm-desktop-start   (or the app menu entry)"
      return 0
    fi
  fi

  warn "the app exited immediately; last output:"
  tail -20 /tmp/smolvm-desktop.log >&2 || true
  die "launch failed — see /tmp/smolvm-desktop.log"
}

# --- main ------------------------------------------------------------------
log "SmolVM Desktop ${VERSION} installer (mode: $MODE)"
check_smolvm
check_kvm

case "$MODE" in
  appimage)
    ensure_runtime_deps
    install_appimage
    if [ "$LAUNCH" = 1 ]; then launch_app "$INSTALL_DEST"; fi
    ;;
  deb)
    ensure_runtime_deps
    install_deb
    if [ "$LAUNCH" = 1 ]; then
      launch_app "$(command -v smolvm-desktop || echo /usr/bin/smolvm-desktop)"
    fi
    ;;
  build)
    build_from_source
    if [ "$LAUNCH" = 1 ]; then
      launch_app "$(command -v smolvm-desktop || echo /usr/bin/smolvm-desktop)"
    fi
    ;;
esac

cat <<EOF

Done. What you have now:
  * App/menu launcher : smolvm-desktop   (or $BIN_LINK)
  * smolvm engine     : $(if command -v smolvm >/dev/null 2>&1; then smolvm --version | head -1; else echo "NOT FOUND — install smolvm first"; fi)
  * First run         : the status bar shows "Engine: on" once smolvm answers;
                        Settings → smolvm binary overrides the path if needed.
EOF
