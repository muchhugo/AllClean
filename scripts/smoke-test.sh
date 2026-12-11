#!/usr/bin/env bash
# Opens the built app on this Mac, takes screenshots and fails if it crashed or froze.
# Used by CI. Usage: ./scripts/smoke-test.sh build/arm64/AllClean.app
set -uo pipefail

APP="${1:?path to AllClean.app}"
BIN="$APP/Contents/MacOS/AllClean"
OUT="$(cd "$(dirname "$0")/.." && pwd)/build/smoke"
REPORTS="$HOME/Library/Logs/DiagnosticReports"
DOMAIN="io.github.muchhugo.allclean"
mkdir -p "$OUT"
rm -f "$REPORTS"/AllClean* 2>/dev/null
failed=0

shot() { screencapture -x "$OUT/$1.png" || echo "screenshot $1 failed"; }

# Runs the app for a while; $1 = name, $2 = seconds, rest = env.
run() {
  local name="$1" seconds="$2"; shift 2
  env "$@" "$BIN" >"$OUT/$name.log" 2>&1 &
  local pid=$!
  sleep 4
  osascript -e 'tell application "System Events" to set frontmost of (first process whose unix id is '"$pid"') to true' 2>/dev/null
  sleep 2
  shot "$name-start"
  # The main thread must answer: a frozen app makes this sample show it stuck in one place.
  sleep "$seconds"
  if kill -0 "$pid" 2>/dev/null; then
    shot "$name-end"
    sample "$pid" 2 -file "$OUT/$name-sample.txt" >/dev/null 2>&1
    kill "$pid"; wait "$pid" 2>/dev/null
    echo "$name: app still running after $((seconds + 6)) s"
  else
    echo "$name: app exited early"
    failed=1
  fi
}

defaults delete "$DOMAIN" >/dev/null 2>&1
run welcome 4
run scan 60 ALLCLEAN_SCAN_ON_LAUNCH=1
defaults write "$DOMAIN" appearance dark
run dark 30 ALLCLEAN_SCAN_ON_LAUNCH=1
defaults delete "$DOMAIN" >/dev/null 2>&1

sleep 3
if ls "$REPORTS"/AllClean* >/dev/null 2>&1; then
  echo "Crash report found:"
  cp "$REPORTS"/AllClean* "$OUT/" 2>/dev/null
  head -80 "$REPORTS"/AllClean*
  failed=1
fi
exit $failed
