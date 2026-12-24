#!/bin/bash
# Double-click this in Finder to start Puppi3's Track Analyzer: it opens the web page, where the Setup tab takes it from
# there (the first time it downloads the models).
# Keep this window open while you use the page; close it (or press Ctrl-C) to stop. While it runs, a puppy in the menu
# bar opens the page, shows what's running and quits it (not with --no-open).
# On Linux, run it from a terminal: ./"Start Puppi3's Track Analyzer.command"
# From a terminal it takes `web`'s switches, e.g. --no-open (don't open the page) or --port 8800.

cd "$(dirname "$0")" || exit 1
export PATH="$HOME/.local/bin:$HOME/.cargo/bin:/opt/homebrew/bin:/usr/local/bin:$PATH"

# `web` gets every switch as typed; these three also matter here
PORT=8766 OPEN="" ONCE="" prev=""
for a in "$@"; do
  [ "$prev" = --port ] && PORT="$a"
  case "$a" in
    --port=*) PORT="${a#*=}" ;;
    --no-open) OPEN="--no-open" ;;
    --export | --export=* | -h | --help) ONCE=1 ;; # no page is started
  esac
  prev="$a"
done
URL="http://127.0.0.1:$PORT/"

open_page() {
  if [ "$(uname)" = Darwin ]; then open "$1"; else xdg-open "$1" >/dev/null 2>&1 || echo "Open $1 in your browser."; fi
}

fail() {
  echo
  echo "$1"
  echo "README.md, section 1, has the same steps to do by hand."
  read -r -n 1 -p "Press any key to close this window. "
  exit 1
}

if [ -z "$ONCE" ] && curl -fs -o /dev/null "${URL}api/libraries" 2>/dev/null; then
  if [ -n "$OPEN" ]; then
    echo "Puppi3's Track Analyzer is already running: $URL"
  else
    echo "Puppi3's Track Analyzer is already running: opening the page."
    open_page "$URL"
  fi
  exit 0
fi

# Intel Macs stay on 1.5 (docs/RUST.md Decisions): 2.0 has a binary for Apple silicon only (Rosetta's shell says 1 too)
if [ "$(uname)" = Darwin ] && [ "$(sysctl -n hw.optional.arm64 2>/dev/null)" != 1 ]; then
  fail "This version needs a Mac with Apple silicon (M1 or later). On an Intel Mac, keep using version 1.5: the newest 1.5 zip is on https://github.com/puppi3-music/puppi3s-track-analyzer/releases"
fi
if [ "$(uname)" = Linux ] && [ "$(uname -m)" != x86_64 ]; then
  fail "On Linux the analyzer needs an x86_64 (Intel/AMD) computer: its audio library has no build for $(uname -m)."
fi

# After an update the page stops with code 75 to be started again: start the new version.
# (An update replaces this file with a new one; bash keeps reading this copy, and the loop is read whole anyway.)
export TRACK_ANALYZER_LAUNCHER=window # the page saves this window's lines in logs/web.log too
# The analyzer is the dj-track-analyzer binary: the release zip's bin/<system>/, or a checkout's own build, each with
# FFmpeg's libraries beside it; it finds TensorFlow itself (the data folder's download), so nothing goes on the
# library path.
if [ "$(uname)" = Darwin ]; then SYS=macos-arm64; else SYS=linux-x86_64; fi
APP="$PWD/bin/$SYS/dj-track-analyzer"
[ -x "$APP" ] || APP="$PWD/target/release/dj-track-analyzer"
[ -x "$APP" ] || fail "There's no dj-track-analyzer here: use the release zip, or build it (sh scripts/app-build.sh)."
# a checkout's build that can't start (a bare cargo build before scripts/app-build.sh put FFmpeg's libraries beside it)
case "$APP" in */target/release/*) "$APP" -h >/dev/null 2>&1 ||
  fail "target/release/dj-track-analyzer doesn't start (FFmpeg's libraries aren't beside it): build it with sh scripts/app-build.sh." ;; esac
[ "$(uname)" = Darwin ] && xattr -dr com.apple.quarantine bin 2>/dev/null
[ -n "$ONCE" ] && exec "$APP" web "$@"
# The puppy (crates/starter's follow.rs): it goes when the page stops, so each run gets its own. With --no-open, none.
ICON="$(dirname "$APP")/puppi3s-track-analyzer"
[ -z "$OPEN" ] && [ -x "$ICON" ] || ICON=""
while :; do
  if [ -n "$OPEN" ]; then echo "Starting Puppi3's Track Analyzer."
  else echo "Starting Puppi3's Track Analyzer. The page opens in your browser."; fi
  echo "Keep this window open while you use it; close it (or press Ctrl-C) to stop."
  if [ -n "$ICON" ]; then
    [ "$(uname)" = Darwin ] && echo "The puppy in the menu bar opens the page and quits it too."
    "$ICON" --icon-only "$@" </dev/null >/dev/null 2>&1 &
  fi
  echo
  "$APP" web $OPEN "$@"
  rc=$?
  [ "$rc" = 75 ] || exit "$rc"
  echo
  echo "Restarting with the new version…"
  OPEN="--no-open"
done
