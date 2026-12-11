#!/usr/bin/env bash
# Builds AllClean.app (Apple silicon + Intel) and zips it into build/.
# Usage: ./scripts/build-app.sh [version]
set -euo pipefail

VERSION="${1:-0.0.0}"
BUILD_NUMBER="${GITHUB_RUN_NUMBER:-1}"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

# 1. The engine (Rust): one library with both Mac chips inside.
export MACOSX_DEPLOYMENT_TARGET=14.0
if command -v rustup >/dev/null; then
  rustup target add aarch64-apple-darwin x86_64-apple-darwin >/dev/null
fi
ENGINE_TARGET="$ROOT/engine/target"
for target in aarch64-apple-darwin x86_64-apple-darwin; do
  cargo build --manifest-path engine/Cargo.toml --release --lib --target "$target"
done
mkdir -p "$ENGINE_TARGET/universal"
lipo -create \
  "$ENGINE_TARGET/aarch64-apple-darwin/release/liballclean_engine.a" \
  "$ENGINE_TARGET/x86_64-apple-darwin/release/liballclean_engine.a" \
  -output "$ENGINE_TARGET/universal/liballclean_engine.a"
lipo -info "$ENGINE_TARGET/universal/liballclean_engine.a"

# 2. The app (SwiftUI), linked with the engine.
swift build -c release --arch arm64 --arch x86_64
BIN_DIR="$(swift build -c release --arch arm64 --arch x86_64 --show-bin-path)"

APP="$ROOT/build/AllClean.app"
rm -rf "$ROOT/build"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$BIN_DIR/AllClean" "$APP/Contents/MacOS/AllClean"
sed -e "s/__VERSION__/$VERSION/g" -e "s/__BUILD__/$BUILD_NUMBER/g" Resources/Info.plist > "$APP/Contents/Info.plist"

# App icon, drawn from the same brush path the app uses. The app still works if this step fails.
cat Sources/AllClean/Brand/BrushPath.swift scripts/make-icon.swift > "$ROOT/build/icon-script.swift"
if swift "$ROOT/build/icon-script.swift" "$ROOT/build/icon.png"; then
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
