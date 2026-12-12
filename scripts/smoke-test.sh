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
# With UNTIL set, it stops waiting once the app's log shows that line, and fails without it.
run() {
  local name="$1" seconds="$2"; shift 2
  # The app samples its own main thread whenever it pauses for a moment (see Watchdog.swift).
  mkdir -p "$OUT/pauses-$name"
  env ALLCLEAN_TEST_SAMPLES="$OUT/pauses-$name" "$@" "$BIN" >"$OUT/$name.log" 2>&1 &
  local pid=$!
  sleep 4
  osascript -e 'tell application "System Events" to set frontmost of (first process whose unix id is '"$pid"') to true' 2>/dev/null
  sleep 2
  shot "$name-start"
  # Switching away and back redraws the window, which once ran slow work on the main thread.
  for _ in 1 2 3; do
    osascript -e 'tell application "Finder" to activate' 2>/dev/null
    osascript -e 'tell application "System Events" to set frontmost of (first process whose unix id is '"$pid"') to true' 2>/dev/null
  done
  # The main thread must answer: a frozen app makes this sample show it stuck in one place.
  local waited=0
  while [ "$waited" -lt "$seconds" ]; do
    if [ -n "${UNTIL:-}" ] && grep -q "$UNTIL" "$OUT/$name.log"; then
      sleep 3
      break
    fi
    sleep 1
    waited=$((waited + 1))
  done
  if [ -n "${UNTIL:-}" ] && ! grep -q "$UNTIL" "$OUT/$name.log"; then
    echo "$name: no \"$UNTIL\" in the log after $seconds s"
    failed=1
  fi
  if kill -0 "$pid" 2>/dev/null; then
    shot "$name-end"
    sample "$pid" 2 -file "$OUT/$name-sample.txt" >/dev/null 2>&1
    kill "$pid"; wait "$pid" 2>/dev/null
    echo "$name: app still running after $((waited + 6)) s"
    # Where the main thread spends its time: an idle app sits in mach_msg inside the run loop.
    echo "$name: main thread, heaviest frames:"
    awk '/^Call graph:/{on=1} on&&/Thread_[0-9]+.*main-thread/{t=1} t{print; n++} n>=14{exit}' \
      "$OUT/$name-sample.txt" | cut -c1-160
    echo "$name: app log:"
    grep -E "AllClean (scan|engine|main thread|opened)" "$OUT/$name.log" || echo "  (no scan lines)"
    # SwiftUI prints this when a view depends on itself; the part of the window caught in
    # the loop stops drawing and stays blank.
    if grep -q "AttributeGraph: cycle" "$OUT/$name.log"; then
      echo "$name: SwiftUI found a layout loop, part of the window would stay blank:"
      grep -m 5 "AttributeGraph" "$OUT/$name.log"
      failed=1
    fi
    # The app logs every time its main thread stops answering. Two seconds is when macOS
    # starts showing the spinning wheel, so a block that long fails the test.
    if grep -q "main thread blocked for" "$OUT/$name.log"; then
      # Where the main thread was during each pause, busiest functions first.
      for pause in $(ls "$OUT/pauses-$name"/pause-*.txt 2>/dev/null | head -4); do
        # The main thread's hot path: frames seen in at least a third of the samples.
        echo "$name: $(basename "$pause" .txt), main thread:"
        awk '/^Call graph:/{on=1} on&&/Thread_[0-9]+/{t=/main-thread/} on&&t{
               line=$0; sub(/^[ +!:|]*/, "", line); split(line, f, " ")
               if (f[1] + 0 >= 300) print line }' "$pause" \
          | sed -E 's/ +\[0x[0-9a-f]+\]//; s/ +\+ [0-9]+ *$//' | tail -28 | cut -c1-150
      done
    fi
    if awk '/main thread blocked for/{ if ($(NF-1) + 0 >= 2) bad=1 } END{ exit !bad }' "$OUT/$name.log"; then
      echo "$name: the main thread was blocked, the window would not answer clicks"
      failed=1
    fi
  else
    echo "$name: app exited early"
    failed=1
  fi
}

defaults delete "$DOMAIN" >/dev/null 2>&1
run welcome 4
# Pretends the free space takes 5 s to read, as it can on a Mac with local snapshots.
run slow-disk 8 ALLCLEAN_TEST_SLOW_DISK=5
# Clicks through the pages, the review groups and the tools included, as a person would.
# Each page is saved as a picture, and a page whose sidebar or header drew nothing fails.
mkdir -p "$OUT/pages"
run pages 120 ALLCLEAN_TEST_PAGES=largeFiles,overview,uninstaller,system,protection,largeFiles,developer,settings,diskMap,duplicates,suggestedApps,trashes,loginItems,branches,onboarding,appDetail \
  ALLCLEAN_TEST_SHOTS="$OUT/pages"
HERE="$(cd "$(dirname "$0")" && pwd)"
swift "$HERE/check-window-shots.swift" "$OUT"/pages/*.png || failed=1
# A full scan: the quick results show first, then the review groups run in the background
# while the window must keep answering. The end picture shows the overview with their cards.
# It must end: the quick part and then every review group, each held to its own time limit.
UNTIL="AllClean scan review finished" run scan 300 ALLCLEAN_SCAN_ON_LAUNCH=1 ALLCLEAN_SCAN_MODE=full
defaults write "$DOMAIN" appearance dark
UNTIL="AllClean scan finished" run dark 30 ALLCLEAN_SCAN_ON_LAUNCH=1 ALLCLEAN_SCAN_MODE=quick
# The pages again, dark and in Spanish, where the empty sidebar was first seen.
defaults write "$DOMAIN" language es
mkdir -p "$OUT/pages-dark-es"
run pages-dark-es 80 ALLCLEAN_TEST_PAGES=largeFiles,uninstaller,overview,settings,diskMap,suggestedApps,loginItems,onboarding,appDetail \
  ALLCLEAN_TEST_SHOTS="$OUT/pages-dark-es"
swift "$HERE/check-window-shots.swift" "$OUT"/pages-dark-es/*.png || failed=1
defaults delete "$DOMAIN" >/dev/null 2>&1

# The disk image: mounts it and lists what the Finder will show.
DMG="$(ls "$(dirname "$OUT")"/AllClean-*-apple-silicon.dmg 2>/dev/null | head -1)"
if [ -n "$DMG" ]; then
  MOUNT="$(hdiutil attach -nobrowse -readonly "$DMG" | awk -F'\t' '/\/Volumes\//{print $NF}')"
  [ -n "$MOUNT" ] || { echo "DMG did not mount"; exit 1; }
  echo "DMG mounted at $MOUNT:"
  ls -la "$MOUNT" "$MOUNT/.background" 2>&1
  [ -L "$MOUNT/Applications" ] && [ -d "$MOUNT/AllClean.app" ] && [ -f "$MOUNT/.DS_Store" ] \
    || { echo "DMG is missing the app, the Applications link or the window layout"; failed=1; }
  open "$MOUNT"; sleep 4; shot "dmg-window"
  osascript -e 'tell application "Finder" to close every window' 2>/dev/null
  hdiutil detach "$MOUNT" -quiet || hdiutil detach "$MOUNT" -force -quiet
fi

sleep 3
if ls "$REPORTS"/AllClean* >/dev/null 2>&1; then
  echo "Crash report found:"
  cp "$REPORTS"/AllClean* "$OUT/" 2>/dev/null
  head -80 "$REPORTS"/AllClean*
  failed=1
fi
exit $failed
