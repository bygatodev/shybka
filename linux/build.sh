#!/usr/bin/env bash
# Збирає Шибку для Linux (Intel/AMD, а з CPU=aarch64 - ARM: Raspberry Pi, ноутбуки на Snapdragon): пакунок .deb і AppImage. Працює з glibc 2.31 і новішою (Ubuntu 20.04, Debian 11, Fedora 32).
# Потрібні: Rust, CMake, Ninja, dpkg-deb, `pip install ziglang cargo-zigbuild`; APPIMAGETOOL - шлях до appimagetool (без нього буде лише .deb).
set -euo pipefail
cd "$(dirname "$0")/.."
export CMAKE_GENERATOR=Ninja
CPU="${CPU:-x86_64}"; case "$CPU" in x86_64) DEB=amd64;; aarch64) DEB=arm64;; *) echo "Невідомий процесор: $CPU"; exit 1;; esac
# Окремо, бо разом у них інші можливості спільних бібліотек. CAD потребує до 8 ГБ пам'яті й перший раз збирається близько години.
T="${CARGO_TARGET_DIR:-target}"; B="$T/$CPU-unknown-linux-gnu/dist"
# CAD=/шлях/libshybka_cad.so бере готову бібліотеку (лежить у попередньому .deb: usr/lib/shybka), якщо crates/cad не змінювався.
if [ -n "${CAD:-}" ]; then mkdir -p "$B"; [ "$CAD" -ef "$B/libshybka_cad.so" ] || cp "$CAD" "$B/libshybka_cad.so"; PARTS="shybka"; else PARTS="shybka-cad shybka"; fi
for p in $PARTS; do cargo zigbuild --locked --profile dist --target "$CPU-unknown-linux-gnu.2.31" -p $p; done
O="$T/linux-$CPU"
VER="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
rm -rf "$O"; R="$O/root"
install -Dm755 "$B/shybka" "$R/usr/lib/shybka/shybka"
install -Dm644 "$B/libshybka_cad.so" "$R/usr/lib/shybka/libshybka_cad.so"
mkdir -p "$R/usr/bin"; ln -s ../lib/shybka/shybka "$R/usr/bin/shybka"
install -Dm644 assets/logo.svg "$R/usr/share/icons/hicolor/scalable/apps/shybka.svg"
install -Dm644 assets/logo.png "$R/usr/share/icons/hicolor/512x512/apps/shybka.png"
install -Dm644 linux/shybka.xml "$R/usr/share/mime/packages/shybka.xml"
for f in LICENSE NOTICE LICENSES.txt; do install -Dm644 "$f" "$R/usr/share/doc/shybka/$f"; done
MIME="$(grep -o 'mime-type type="[^"]*"' linux/shybka.xml | cut -d'"' -f2 | tr '\n' ';')"
mkdir -p "$R/usr/share/applications" "$R/usr/share/thumbnailers"
sed "s|@MIME@|$MIME|" linux/shybka.desktop > "$R/usr/share/applications/shybka.desktop"
sed "s|@MIME@|$MIME|" linux/shybka.thumbnailer > "$R/usr/share/thumbnailers/shybka.thumbnailer"
# --- deb
D="$O/deb"; cp -a "$R" "$D"; mkdir -p "$D/DEBIAN"
cat > "$D/DEBIAN/control" <<C
Package: shybka
Version: $VER
Architecture: $DEB
Maintainer: gato <noreply@github.com>
Section: graphics
Priority: optional
Installed-Size: $(du -sk "$R" | cut -f1)
Depends: libc6 (>= 2.31), libgl1, libegl1, libx11-6, libx11-xcb1, libxcb1, libxcursor1, libxi6, libxkbcommon0, libxkbcommon-x11-0
Recommends: xdg-desktop-portal, desktop-file-utils, shared-mime-info
Homepage: https://github.com/bygatodev/shybka
Description: Fast 3D model viewer
 Opens STL, 3MF, OBJ, STEP, IGES, FBX and dozens of other formats.
 Section cuts, ruler, slicer filaments and plates, export and thumbnails.
C
dpkg-deb --root-owner-group -Zxz -b "$D" "$O/shybka_${VER}_$DEB.deb" >/dev/null
# --- AppImage
if [ -n "${APPIMAGETOOL:-}" ]; then
  A="$O/AppDir"; cp -a "$R" "$A"
  cp "$R/usr/share/applications/shybka.desktop" "$A/"; cp assets/logo.svg "$A/shybka.svg"; ln -s shybka.svg "$A/.DirIcon"
  printf '#!/bin/sh\nexec "$(dirname "$(readlink -f "$0")")/usr/lib/shybka/shybka" "$@"\n' > "$A/AppRun"; chmod 755 "$A/AppRun"
  ARCH=$CPU "$APPIMAGETOOL" ${APPIMAGE_RUNTIME:+--runtime-file "$APPIMAGE_RUNTIME"} --no-appstream "$A" "$O/Shybka-$VER-$CPU.AppImage"
fi
ls -la "$O"/*.deb "$O"/*.AppImage 2>/dev/null
