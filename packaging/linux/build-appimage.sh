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
mkdir -p "$appdir/usr/bin" "$appdir/usr/share/applications" "$appdir/usr/share/doc/allclean" \
  "$appdir/usr/share/metainfo"

install -m 755 "$binary" "$appdir/usr/bin/allclean"
install -m 644 "$here/allclean.desktop" "$appdir/usr/share/applications/allclean.desktop"
cp -r "$here/icons" "$appdir/usr/share/icons"
install -m 644 "$desktop/NOTICE" "$desktop/LICENSE-APACHE-gpui" "$here/../../LICENSE" "$here/copyright" \
  "$appdir/usr/share/doc/allclean/"
# Software centers and AppImage catalogs read the app's name, summary and links from here.
install -m 644 "$here/io.github.muchhugo.AllClean.metainfo.xml" "$appdir/usr/share/metainfo/"

# The AppImage root needs the desktop file, the icon and an AppRun.
cp "$here/allclean.desktop" "$appdir/allclean.desktop"
cp "$here/icons/hicolor/256x256/apps/allclean.png" "$appdir/allclean.png"
ln -s allclean.png "$appdir/.DirIcon"
# AppRun starts the program and nothing else: no LD_LIBRARY_PATH, so no libraries are
# loaded from the AppImage or from the folder it was started in.
cat > "$appdir/AppRun" <<'RUN'
#!/bin/sh
here="$(dirname "$(readlink -f "$0")")"
exec "$here/usr/bin/allclean" "$@"
RUN
chmod 755 "$appdir/AppRun"

mkdir -p "$out"
# The metainfo file is checked by appstreamcli in CI instead (see desktop.yml).
ARCH=x86_64 APPIMAGE_EXTRACT_AND_RUN=1 "$tool" --no-appstream --runtime-file "$runtime" "$appdir" "$out/AllClean-$version-x86_64.AppImage"
