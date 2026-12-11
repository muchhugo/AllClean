#!/usr/bin/env bash
# Builds AllClean.app (Apple silicon + Intel) and zips it into build/.
# Usage: ./scripts/build-app.sh [version]
set -euo pipefail

VERSION="${1:-0.0.0}"
BUILD_NUMBER="${GITHUB_RUN_NUMBER:-1}"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

swift build -c release --arch arm64 --arch x86_64
BIN_DIR="$(swift build -c release --arch arm64 --arch x86_64 --show-bin-path)"

APP="$ROOT/build/AllClean.app"
rm -rf "$ROOT/build"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$BIN_DIR/AllClean" "$APP/Contents/MacOS/AllClean"
sed -e "s/__VERSION__/$VERSION/g" -e "s/__BUILD__/$BUILD_NUMBER/g" Resources/Info.plist > "$APP/Contents/Info.plist"

# App icon, drawn by a small script. The app still works if this step fails.
if swift scripts/make-icon.swift "$ROOT/build/icon.png"; then
  ICONSET="$ROOT/build/AppIcon.iconset"
  mkdir -p "$ICONSET"
  for s in 16 32 128 256 512; do
    sips -z "$s" "$s" "$ROOT/build/icon.png" --out "$ICONSET/icon_${s}x${s}.png" >/dev/null
    d=$((s * 2))
    sips -z "$d" "$d" "$ROOT/build/icon.png" --out "$ICONSET/icon_${s}x${s}@2x.png" >/dev/null
  done
  iconutil -c icns "$ICONSET" -o "$APP/Contents/Resources/AppIcon.icns" || echo "icon skipped"
else
  echo "icon skipped"
fi

# Ad-hoc signature: no Apple Developer account needed, but macOS will ask once before opening.
codesign --force --deep --sign - "$APP"

cd "$ROOT/build"
ditto -c -k --sequesterRsrc --keepParent AllClean.app "AllClean-$VERSION.zip"
echo "Built build/AllClean-$VERSION.zip"
