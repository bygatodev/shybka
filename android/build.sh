#!/usr/bin/env bash
# Збирає Shybka.apk для телефонів arm64.
# Потрібні: Rust із ціллю aarch64-linux-android, NDK r28, SDK build-tools 35, платформа 35, JDK 17+, CMake, Ninja.
#   ANDROID_NDK_ROOT, BUILD_TOOLS, PLATFORM - теки NDK, build-tools і platforms/android-35
#   SHYBKA_KEY, SHYBKA_KEY_PASS             - сховище ключів і пароль до нього; без них вийде непідписаний APK: його підписує `shybka-key` (`crates/key`)
set -euo pipefail
cd "$(dirname "$0")"
: "${ANDROID_NDK_ROOT:?}" "${BUILD_TOOLS:?}" "${PLATFORM:?}"
B="$ANDROID_NDK_ROOT/toolchains/llvm/prebuilt/linux-x86_64/bin"
export CC_aarch64_linux_android="$B/aarch64-linux-android26-clang" CXX_aarch64_linux_android="$B/aarch64-linux-android26-clang++" AR_aarch64_linux_android="$B/llvm-ar"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$B/aarch64-linux-android26-clang++" CMAKE_GENERATOR=Ninja
cargo build --release --locked --target aarch64-linux-android
T="${CARGO_TARGET_DIR:-target}"; O="$T/apk"
rm -rf "$O"; mkdir -p "$O/classes" "$O/lib/arm64-v8a"
VER="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
IFS=. read -r a b c <<< "$VER"
# TRIAL=1: пробна версія стає поруч зі звичайною, під іншою назвою.
cp AndroidManifest.xml "$O/"; cp -r res "$O/res"
if [ -n "${TRIAL:-}" ]; then
  sed -i 's/dev\.bygato\.shybka\.files/dev.bygato.shybka.proba.files/' "$O/AndroidManifest.xml"
  sed -i 's/>Шибка</>Шибка проба</' "$O/res/values/app.xml"; sed -i 's/>Shybka</>Shybka trial</' "$O/res/values-en/app.xml"
fi
"$BUILD_TOOLS/aapt2" compile --dir "$O/res" -o "$O/res.zip"
"$BUILD_TOOLS/aapt2" link -o "$O/raw.apk" -I "$PLATFORM/android.jar" --manifest "$O/AndroidManifest.xml" ${TRIAL:+--rename-manifest-package dev.bygato.shybka.proba} --version-name "$VER" --version-code "$((a * 10000 + b * 100 + c))${BUILD:-00}" "$O/res.zip"
javac -nowarn -Xlint:-options -source 11 -target 11 -classpath "$PLATFORM/android.jar" -d "$O/classes" java/dev/bygato/shybka/*.java
"$BUILD_TOOLS/d8" --release --min-api 26 --lib "$PLATFORM/android.jar" --output "$O" $(find "$O/classes" -name '*.class')
cp "$T/aarch64-linux-android/release/libshybka.so" "$O/lib/arm64-v8a/"
(cd "$O" && zip -q -9 raw.apk classes.dex lib/arm64-v8a/libshybka.so)
"$BUILD_TOOLS/zipalign" -f -P 16 4 "$O/raw.apk" "$O/aligned.apk"
if [ -z "${SHYBKA_KEY:-}" ]; then mv "$O/aligned.apk" "$O/Shybka-$VER-unsigned.apk"; echo "$O/Shybka-$VER-unsigned.apk"; exit; fi
: "${SHYBKA_KEY_PASS:?}"
"$BUILD_TOOLS/apksigner" sign --ks "$SHYBKA_KEY" --ks-pass env:SHYBKA_KEY_PASS --out "$O/Shybka-$VER.apk" "$O/aligned.apk"
"$BUILD_TOOLS/apksigner" verify "$O/Shybka-$VER.apk"
echo "$O/Shybka-$VER.apk"
