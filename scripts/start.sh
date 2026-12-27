#!/usr/bin/env bash
# Start / manage SmolVM Desktop.
#
#   ./scripts/start.sh              start (no-op if already running)
#   ./scripts/start.sh --status     show runtime status
#   ./scripts/start.sh --show       bring the window up (also works when the
#                                   window is hidden in the tray)
#   ./scripts/start.sh --follow     start if needed, then tail the app log
#   ./scripts/start.sh --stop       stop the running app
#   ./scripts/start.sh --foreground run in this terminal (logs to stdout)
#   ./scripts/start.sh --new        force a second instance
#
# The app inherits PATH with ~/.local/bin prepended, so it always finds the
# `smolvm` engine no matter how you launch it (menu, terminal, cron…).

set -euo pipefail

STATE_DIR="${XDG_STATE_HOME:-$HOME/.local/state}/smolvm-desktop"
HOST_LIBS_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/smolvm-desktop/appimage"
LOG_FILE="$STATE_DIR/app.log"
PID_FILE="$STATE_DIR/app.pid"
export PATH="$HOME/.local/bin:$HOME/.bun/bin:$PATH"

MODE="start"
for arg in "$@"; do
  case "$arg" in
    --status)     MODE="status" ;;
    --show)       MODE="show" ;;
    --stop)       MODE="stop" ;;
    --follow)     MODE="follow" ;;
    --foreground) MODE="foreground" ;;
    --new)        MODE="new" ;;
    -h|--help)    sed -n '2,13p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
    *)            echo "unknown option: $arg (see --help)" >&2; exit 2 ;;
  esac
done

log()  { printf '\033[1;32m==>\033[0m %s\n' "$*"; }
warn() { printf '\033[1;33m[warn]\033[0m %s\n' "$*" >&2; }

# --- locate the app --------------------------------------------------------
find_app() {
  if [ -n "${SMOLVM_DESKTOP_APP:-}" ]; then
    printf '%s' "$SMOLVM_DESKTOP_APP"
    return 0
  fi
  local f
  # Newest AppImage in the installer's directory.
  f="$(ls -1t "$HOME"/Applications/SmolVM.Desktop_*.AppImage 2>/dev/null | head -1 || true)"
  if [ -n "$f" ]; then printf '%s' "$f"; return 0; fi
  # Symlink made by the installer.
  if [ -x "$HOME/.local/bin/smolvm-desktop" ]; then
    printf '%s' "$HOME/.local/bin/smolvm-desktop"
    return 0
  fi
  # System install (.deb).
  if command -v smolvm-desktop >/dev/null 2>&1; then
    command -v smolvm-desktop
    return 0
  fi
  return 1
}

# PIDs whose cmdline contains `pat` (literal). `pgrep -f` would treat the
# pattern as an extended regex and release file names contain `+`, which made
# a running app look "stopped". Never returns this script's own pid.
pids_with_cmdline() {
  local pat="$1" p cmd
  if [ -d /proc ]; then
    for p in /proc/[0-9]*; do
      [ "${p##*/}" = "$$" ] && continue
      [ -r "$p/cmdline" ] || continue
      cmd="$(tr '\0' ' ' <"$p/cmdline" 2>/dev/null || true)"
      case "$cmd" in
        *"$pat"*) printf '%s\n' "${p##*/}" ;;
      esac
    done
    return 0
  fi
  local re
  re="$(printf '%s' "$pat" | sed 's/[][\\.^$*+?(){}|]/\\&/g')"
  pgrep -f "$re" 2>/dev/null | grep -v "^$$\$" || true
}

# PIDs whose process name (comm) is exactly `name` — catches the inner app
# that the AppImage runtime spawns as a child.
pids_named() {
  local name="$1" p
  for p in /proc/[0-9]*; do
    [ "${p##*/}" = "$$" ] && continue
    [ -r "$p/comm" ] || continue
    if [ "$(cat "$p/comm" 2>/dev/null)" = "$name" ]; then
      printf '%s\n' "${p##*/}"
    fi
  done
}

# Everything that belongs to the app: AppImage runtime(s) + inner process.
app_pids() {
  { pids_with_cmdline "$1"; pids_named "smolvm-desktop"; } | sort -u
}

is_running() {
  local app="$1" pids
  pids="$(app_pids "$(basename "$app")")"
  [ -n "$pids" ]
}

# --- preflight (warnings only) --------------------------------------------
preflight() {
  if ! command -v smolvm >/dev/null 2>&1; then
    warn "smolvm not found on PATH — the app will show 'Engine: off' until you"
    warn "  install it (curl -sSL https://smolmachines.com/install.sh | bash)"
    warn "  or point Settings → smolvm binary at its location."
  fi
  if [ "$(uname -s)" = "Linux" ] && [ ! -e /dev/kvm ]; then
    warn "/dev/kvm missing — machines will not start (enable virtualization in BIOS)."
  fi
}

# --- actions ---------------------------------------------------------------
do_status() {
  local app="$1" pids smol
  smol="$(command -v smolvm >/dev/null 2>&1 && smolvm --version | head -1 || echo 'not found')"
  pids="$(app_pids "$(basename "$app")")"
  echo "app      : $app"
  echo "state    : $([ -n "$pids" ] && echo "running (pid ${pids//$'\n'/, })" || echo "stopped")"
  echo "window   : $(window_state)"
  echo "smolvm   : $smol"
  echo "kvm      : $([ -e /dev/kvm ] && echo ok || echo missing)"
  echo "log      : $LOG_FILE"
  [ -n "$pids" ] || return 0
  local pid uptime_s
  pid="${pids%%$'\n'*}"
  uptime_s=$(( $(date +%s) - $(stat -c %Y "/proc/$pid" 2>/dev/null || date +%s) ))
  echo "uptime   : $((uptime_s / 60))m $((uptime_s % 60))s"
  if command -v smolvm >/dev/null 2>&1; then
    echo "engine   : $(smolvm --version >/dev/null 2>&1 && echo 'on (smolvm responds)' || echo 'off')"
  fi
}

# Best-effort window probe (X11 only): prints visible|hidden|unknown.
window_state() {
  command -v xwininfo >/dev/null 2>&1 || { echo "unknown"; return 0; }
  local id
  id="$(xwininfo -root -tree 2>/dev/null |
        grep -i '"SmolVM Desktop"' |
        head -1 |
        awk '{print $1}' || true)"
  [ -n "$id" ] || { echo "none"; return 0; }
  if xwininfo -id "$id" 2>/dev/null | grep -q "Map State: IsViewable"; then
    echo "visible"
  else
    echo "hidden"
  fi
}

launch_once() { # launch_once <app> [extra env assignments...]
  local app="$1"
  shift
  env PATH="$PATH" "$@" setsid nohup "$app" >>"$LOG_FILE" 2>&1 &
  LAUNCHED_PID=$!
}

start_app() {
  local app="$1"
  mkdir -p "$STATE_DIR"

  if [ "$MODE" != "new" ] && is_running "$app"; then
    # With the single-instance plugin a fresh launch forwards to the running
    # process and re-shows the window (closing only hides it to the tray).
    log "already running — asking it to show its window…"
    launch_once "$app"
    sleep 2
    do_status "$app"
    return 0
  fi

  preflight
  if [ "$MODE" = "foreground" ]; then
    log "starting in foreground (Ctrl-C to quit)…"
    exec env PATH="$PATH" "$app"
  fi

  log "starting SmolVM Desktop…"
  # Rotate so stale EGL errors from a previous build can't trigger the
  # host-library fallback for a fixed build.
  if [ -s "$LOG_FILE" ]; then
    mv -f "$LOG_FILE" "$LOG_FILE.1" 2>/dev/null || true
  fi
  : >>"$LOG_FILE"
  LAUNCHED_PID=""
  launch_once "$app"
  echo "$LAUNCHED_PID" >"$PID_FILE"

  # First attempt: give the webview a moment to map its window. Note the
  # AppImage's outer process stays alive even when its WebProcess crashes,
  # so a live pid alone is NOT success — the log decides.
  sleep 4
  if kill -0 "$LAUNCHED_PID" 2>/dev/null &&
     ! tail -30 "$LOG_FILE" 2>/dev/null | grep -qi "EGL_BAD_PARAMETER\|Aborting"; then
    log "running (pid $LAUNCHED_PID), window: $(window_state)"
    log "log: $LOG_FILE"
    return 0
  fi

  # The AppImage bundles the build machine's libraries (libwebkit2gtk, glib,
  # gstreamer) and its binary has RUNPATH=$ORIGIN/../lib, so on hosts with a
  # newer GL/gtk stack the bundled WebKit dies with
  # "Could not create default EGL display: EGL_BAD_PARAMETER. Aborting..."
  # and the window stays blank. Software-rendering env vars do NOT fix it —
  # the only fix is to run the app against the HOST libraries (which is what
  # the .deb install does). Detect the failure and fall back automatically.
  if tail -30 "$LOG_FILE" 2>/dev/null | grep -qi "EGL_BAD_PARAMETER\|Aborting"; then
    warn "bundled WebKit failed on this host's GL stack — switching to host libraries"
    # Kill the half-alive instance (its WebProcess is already dead).
    local p
    for p in $(app_pids "$(basename "$app")"); do
      kill -TERM "$p" 2>/dev/null || true
    done
    sleep 1

    local copy
    if copy="$(host_libs_copy "$app")" && [ -n "$copy" ]; then
      launch_host_libs "$copy"
      sleep 4
      if kill -0 "$LAUNCHED_PID" 2>/dev/null; then
        log "running against host libraries (pid $LAUNCHED_PID), window: $(window_state)"
        log "log: $LOG_FILE"
        return 0
      fi
      warn "host-library launch also failed; last output:"
      tail -20 "$LOG_FILE" >&2 || true
      return 1
    fi
    warn "could not prepare a host-library copy (is libwebkit2gtk-4.1 installed?"
    warn "  Debian/Ubuntu: sudo apt install libwebkit2gtk-4.1-0 — or install the"
    warn "  .deb from the release page instead of the AppImage)"
  fi

  warn "the app exited immediately; last output:"
  tail -20 "$LOG_FILE" >&2 || true
  return 1
}

# Extract the AppImage once and swap its bundled lib directory for symlinks to
# the host's, so RUNPATH=$ORIGIN/../lib finds host libraries. Re-extracted
# automatically when a newer AppImage is installed.
host_libs_copy() { # host_libs_copy <appimage> -> path (or failure)
  local app="$1" dest="$HOST_LIBS_DIR" tmp
  if [ -x "$dest/usr/bin/smolvm-desktop" ] && [ ! "$app" -nt "$dest/.stamp" ]; then
    printf '%s' "$dest"
    return 0
  fi
  # Host webkit is required for this mode to make sense.
  [ -d /usr/lib/x86_64-linux-gnu/webkit2gtk-4.1 ] || return 1

  # stdout is reserved for the returned path (this runs in $(...)).
  printf '\033[1;32m==>\033[0m %s\n' "preparing host-library copy (one-time, ~263 MB)…" >&2
  tmp="$dest.tmp.$$"
  rm -rf "$tmp"
  mkdir -p "$tmp"
  (cd "$tmp" && "$app" --appimage-extract >/dev/null 2>&1) || { rm -rf "$tmp"; return 1; }
  [ -d "$tmp/squashfs-root/usr/lib" ] || { rm -rf "$tmp"; return 1; }

  # One-time swap: bundled libs aside, host WebKit helpers via symlink.
  if [ ! -d "$tmp/squashfs-root/usr/lib.bundled" ]; then
    mv "$tmp/squashfs-root/usr/lib" "$tmp/squashfs-root/usr/lib.bundled"
    mkdir -p "$tmp/squashfs-root/usr/lib/x86_64-linux-gnu"
    ln -s /usr/lib/x86_64-linux-gnu/webkit2gtk-4.1 \
      "$tmp/squashfs-root/usr/lib/x86_64-linux-gnu/webkit2gtk-4.1"
  fi

  rm -rf "$dest"
  mv "$tmp/squashfs-root" "$dest"
  rm -rf "$tmp"
  touch "$dest/.stamp"
  printf '%s' "$dest"
}

# Launch the extracted copy from its usr/ dir (helpers resolve relative to cwd).
launch_host_libs() { # launch_host_libs <copy-dir>
  local copy="$1"
  (
    cd "$copy/usr" || exit 1
    env PATH="$PATH" nohup ./bin/smolvm-desktop >>"$LOG_FILE" 2>&1 &
    echo $! >"$PID_FILE"
  )
  LAUNCHED_PID="$(cat "$PID_FILE" 2>/dev/null || true)"
  [ -n "$LAUNCHED_PID" ] || LAUNCHED_PID=0
}

stop_app() {
  local app="$1" pids pid
  pids="$(app_pids "$(basename "$app")")"
  if [ -z "$pids" ]; then
    log "not running"
    return 0
  fi
  log "stopping: ${pids//$'\n'/, }"
  # SIGTERM the whole group first: the AppImage runtime is the group leader
  # and the inner app is its child, so one signal reaches both.
  for pid in $pids; do
    kill -TERM -- "-$pid" 2>/dev/null || kill -TERM "$pid" 2>/dev/null || true
  done
  sleep 2
  pids="$(app_pids "$(basename "$app")")"
  if [ -n "$pids" ]; then
    for pid in $pids; do
      kill -KILL -- "-$pid" 2>/dev/null || kill -KILL "$pid" 2>/dev/null || true
    done
  fi
  rm -f "$PID_FILE"
  log "stopped"
}

# --- main ------------------------------------------------------------------
APP="$(find_app || true)"
if [ -z "$APP" ]; then
  cat >&2 <<'EOF'
SmolVM Desktop is not installed. Install it first:

  curl -fsSL https://raw.githubusercontent.com/43622283/smolvm-desktop/main/scripts/install-linux.sh | bash

or build from source (README → Install / Option B), or point this script at
an AppImage with SMOLVM_DESKTOP_APP=/path/to/SmolVM.Desktop_*.AppImage
EOF
  exit 1
fi
[ -x "$APP" ] || chmod +x "$APP" 2>/dev/null || true

case "$MODE" in
  status)     do_status "$APP" ;;
  show)       MODE="show"; start_app "$APP" ;;
  stop)       stop_app "$APP" ;;
  foreground) start_app "$APP" ;;
  follow)
    start_app "$APP"
    log "tailing $LOG_FILE (Ctrl-C to detach)"
    tail -n 50 -f "$LOG_FILE"
    ;;
  new|start)  start_app "$APP" ;;
esac
