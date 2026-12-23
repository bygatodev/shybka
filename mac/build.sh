#!/usr/bin/env bash
# Збирає Shybka.app і образ .dmg на Mac: `mac/build.sh aarch64` або `mac/build.sh x86_64`.
# Потрібні: Xcode (або його Command Line Tools), Rust із ціллю для вибраного процесора, CMake, Ninja.
#   CAD=/шлях/libshybka_cad.dylib - готова бібліотека, якщо crates/cad не змінювався (інакше близько години й до 8 ГБ пам'яті)
#   IDENTITY - назва сертифіката Developer ID. Без нього підпис лише локальний, і перший запуск треба дозволити в налаштуваннях Mac.
set -euo pipefail
cd "$(dirname "$0")/.."
ARCH="${1:-$(uname -m | sed 's/arm64/aarch64/')}"; TARGET="$ARCH-apple-darwin"
export MACOSX_DEPLOYMENT_TARGET=11.0 CMAKE_GENERATOR=Ninja
T="${CARGO_TARGET_DIR:-target}"; B="$T/$TARGET/dist"
# Окремо, бо разом у них інші можливості спільних бібліотек.
cargo build --locked --profile dist --target "$TARGET" -p shybka
[ -n "${CAD:-}" ] || { cargo build --locked --profile dist --target "$TARGET" -p shybka-cad; CAD="$B/libshybka_cad.dylib"; }
VER="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"; IFS=. read -r a b c <<< "$VER"
O="$T/mac-$ARCH"; A="$O/dmg/Shybka.app"
rm -rf "$O"; mkdir -p "$A/Contents/MacOS" "$A/Contents/Frameworks" "$A/Contents/Resources" "$O/Shybka.iconset"
install -m755 "$B/shybka" "$A/Contents/MacOS/shybka"
install -m644 "$CAD" "$A/Contents/Frameworks/libshybka_cad.dylib"
cp LICENSE NOTICE LICENSES.txt "$A/Contents/Resources/"
python3 apple/plist.py mac "$VER" "$((a * 10000 + b * 100 + c))" "$A/Contents/Info.plist"
for s in 16 32 128 256 512; do
  sips -z $s $s apple/icon-mac.png --out "$O/Shybka.iconset/icon_${s}x$s.png" >/dev/null
  sips -z $((s * 2)) $((s * 2)) apple/icon-mac.png --out "$O/Shybka.iconset/icon_${s}x$s@2x.png" >/dev/null
done
iconutil -c icns "$O/Shybka.iconset" -o "$A/Contents/Resources/Shybka.icns"
S=(--force --timestamp=none); [ -n "${IDENTITY:-}" ] && S=(--force --timestamp --options runtime)
codesign "${S[@]}" --sign "${IDENTITY:--}" "$A/Contents/Frameworks/libshybka_cad.dylib"
codesign "${S[@]}" --sign "${IDENTITY:--}" "$A"
codesign --verify --deep --strict "$A"
ln -s /Applications "$O/dmg/Applications"
N=$([ "$ARCH" = aarch64 ] && echo apple-silicon || echo intel)
hdiutil create -quiet -volname Shybka -srcfolder "$O/dmg" -format ULFO -ov "$O/Shybka-$VER-mac-$N.dmg"
ls -la "$O"/*.dmg
