#!/usr/bin/env bash
# Builds AllClean-<version>-x86_64.AppImage from an already built release binary.
# usage: build-appimage.sh <version> <path-to-allclean-binary> <out-dir> <appimagetool> <runtime>
# The runtime is passed in so appimagetool doesn't download one while building.
set -euo pipefail

version="$1"
binary="$2"
out="$3"
tool="$4"
runtime="$5"
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "version must look like 1.2.3" >&2; exit 1; }

here="$(cd "$(dirname "$0")" && pwd)"
desktop="$(cd "$here/../../desktop" && pwd)"
appdir="$(mktemp -d)/AllClean.AppDir"
mkdir -p "$appdir/usr/bin" "$appdir/usr/share/applications" "$appdir/usr/share/doc/allclean"

install -m 755 "$binary" "$appdir/usr/bin/allclean"
install -m 644 "$here/allclean.desktop" "$appdir/usr/share/applications/allclean.desktop"
cp -r "$here/icons" "$appdir/usr/share/icons"
install -m 644 "$desktop/NOTICE" "$desktop/LICENSE-APACHE-gpui" "$here/../../LICENSE" "$appdir/usr/share/doc/allclean/"

# The AppImage root needs the desktop file, the icon and an AppRun.
cp "$here/allclean.desktop" "$appdir/allclean.desktop"
cp "$here/icons/hicolor/256x256/apps/allclean.png" "$appdir/allclean.png"
ln -s allclean.png "$appdir/.DirIcon"
cat > "$appdir/AppRun" <<'RUN'
#!/bin/sh
here="$(dirname "$(readlink -f "$0")")"
exec "$here/usr/bin/allclean" "$@"
RUN
chmod 755 "$appdir/AppRun"

mkdir -p "$out"
ARCH=x86_64 APPIMAGE_EXTRACT_AND_RUN=1 "$tool" --no-appstream --runtime-file "$runtime" "$appdir" "$out/AllClean-$version-x86_64.AppImage"
