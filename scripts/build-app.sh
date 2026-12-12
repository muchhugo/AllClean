#!/usr/bin/env bash
# Builds AllClean.app once per Mac chip and puts each in its own disk image (DMG)
# with the usual "drag to Applications" window, in build/.
# Usage: ./scripts/build-app.sh [version] [arches]   e.g. ./scripts/build-app.sh 0.1.0 "arm64 x86_64"
# Making the DMG needs dmgbuild (pip install dmgbuild); without it only the .app is built.
set -euo pipefail

VERSION="${1:-0.0.0}"
ARCHES="${2:-arm64 x86_64}"
BUILD_NUMBER="${GITHUB_RUN_NUMBER:-1}"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
rm -rf "$ROOT/build"
mkdir -p "$ROOT/build"

# 1. The engine (Rust): one library with both Mac chips inside. Each app links only its own half.
export MACOSX_DEPLOYMENT_TARGET=14.0
if command -v rustup >/dev/null; then
  rustup target add aarch64-apple-darwin x86_64-apple-darwin >/dev/null
fi
ENGINE_TARGET="$ROOT/engine/target"
for target in aarch64-apple-darwin x86_64-apple-darwin; do
  cargo build --manifest-path engine/Cargo.toml --release --locked --lib --target "$target"
done
mkdir -p "$ENGINE_TARGET/universal"
lipo -create \
  "$ENGINE_TARGET/aarch64-apple-darwin/release/liballclean_engine.a" \
  "$ENGINE_TARGET/x86_64-apple-darwin/release/liballclean_engine.a" \
  -output "$ENGINE_TARGET/universal/liballclean_engine.a"

# 2. Pictures shared by both apps: the icon and the disk image background.
ICNS=""
cat Sources/AllClean/Brand/BrushPath.swift scripts/make-icon.swift > "$ROOT/build/icon-script.swift"
if swift "$ROOT/build/icon-script.swift" "$ROOT/build/icon.png"; then
  ICONSET="$ROOT/build/AppIcon.iconset"
  mkdir -p "$ICONSET"
  for s in 16 32 128 256 512; do
    sips -z "$s" "$s" "$ROOT/build/icon.png" --out "$ICONSET/icon_${s}x${s}.png" >/dev/null
    d=$((s * 2))
    sips -z "$d" "$d" "$ROOT/build/icon.png" --out "$ICONSET/icon_${s}x${s}@2x.png" >/dev/null
  done
  iconutil -c icns "$ICONSET" -o "$ROOT/build/AppIcon.icns" && ICNS="$ROOT/build/AppIcon.icns"
fi
[ -n "$ICNS" ] || echo "icon skipped"

BACKGROUND=""
cat Sources/AllClean/Brand/BrushPath.swift scripts/make-dmg-background.swift > "$ROOT/build/dmg-script.swift"
if swift "$ROOT/build/dmg-script.swift" "$ROOT/build/dmg-background.png" "$ROOT/build/dmg-background@2x.png"; then
  # One TIFF with both sizes, so the window is sharp on Retina screens.
  tiffutil -cathidpicheck "$ROOT/build/dmg-background.png" "$ROOT/build/dmg-background@2x.png" \
    -out "$ROOT/build/dmg-background.tiff" && BACKGROUND="$ROOT/build/dmg-background.tiff"
fi

# 3. One app and one disk image per chip.
for arch in $ARCHES; do
  case "$arch" in
    arm64) label="apple-silicon" ;;
    x86_64) label="intel" ;;
    *) echo "unknown arch $arch"; exit 1 ;;
  esac
  swift build -c release --arch "$arch"
  BIN_DIR="$(swift build -c release --arch "$arch" --show-bin-path)"

  OUT="$ROOT/build/$arch"
  APP="$OUT/AllClean.app"
  mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
  cp "$BIN_DIR/AllClean" "$APP/Contents/MacOS/AllClean"
  lipo -info "$APP/Contents/MacOS/AllClean"
  sed -e "s/__VERSION__/$VERSION/g" -e "s/__BUILD__/$BUILD_NUMBER/g" Resources/Info.plist > "$APP/Contents/Info.plist"
  [ -n "$ICNS" ] && cp "$ICNS" "$APP/Contents/Resources/AppIcon.icns"

  # Accent color (the brand blue) for selection, checkboxes and switches.
  xcrun actool Resources/Assets.xcassets --compile "$APP/Contents/Resources" \
    --platform macosx --minimum-deployment-target 14.0 \
    --output-partial-info-plist "$OUT/assets.plist" >/dev/null || echo "asset catalog skipped"

  # Ad-hoc signature: no Apple Developer account needed, but macOS asks once before opening.
  # The hardened runtime needs no paid certificate either: other programs can't inject code
  # into AllClean (DYLD_INSERT_LIBRARIES, debugger attach), so they can't borrow the Full
  # Disk Access the person gave it. No entitlements are added, so library validation stays on.
  codesign --force --deep --options runtime --sign - "$APP"
  codesign --verify --strict --verbose=2 "$APP"
  signature="$(codesign --display --verbose=2 "$APP" 2>&1)"
  grep -E "^(Identifier|CodeDirectory|Signature)" <<<"$signature"
  grep -q "flags=.*runtime" <<<"$signature" \
    || { echo "AllClean.app is missing the hardened runtime"; exit 1; }

  DMG="$ROOT/build/AllClean-$VERSION-$label.dmg"
  if command -v dmgbuild >/dev/null && [ -n "$BACKGROUND" ]; then
    dmgbuild -s packaging/macos/dmg-settings.py \
      -D app="$APP" -D background="$BACKGROUND" -D icon="$ICNS" \
      "AllClean" "$DMG"
  else
    echo "dmgbuild or background missing, plain disk image instead"
    hdiutil create -volname AllClean -srcfolder "$APP" -ov -format UDZO "$DMG"
  fi
  echo "Built $DMG"
done
