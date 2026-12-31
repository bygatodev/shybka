#!/usr/bin/env bash
# Збирає один Shybka.apk для всіх процесорів: ARM 64 і 32 біти, Intel/AMD 64 біти. Телефон під час встановлення бере свою частину.
# Потрібні: Rust із цілями aarch64-linux-android, armv7-linux-androideabi і x86_64-linux-android, NDK r28, SDK build-tools 35, платформа 35, JDK 17+, CMake, Ninja.
#   ANDROID_NDK_ROOT, BUILD_TOOLS, PLATFORM - теки NDK, build-tools і platforms/android-35
#   KAD=1                                  - «Шибка КАД»: окрема програма, яка читає ще й CAD-формати. Без KAD - звичайна Шибка
#   CAD=/шлях/тека                         - готові CAD-бібліотеки, якщо crates/cad не змінювався: тека/arm64-v8a/libshybka_cad.so і так само
#                                            для решти (інакше близько години на кожен процесор і до 8 ГБ пам'яті)
#   ABIS="arm64-v8a"                       - лише ці процесори, для швидкої перевірки
#   SHYBKA_KEY, SHYBKA_KEY_PASS             - сховище ключів і пароль до нього; без них вийде непідписаний APK: його підписує програма «Підпис»
set -euo pipefail
cd "$(dirname "$0")"
: "${ANDROID_NDK_ROOT:?}" "${BUILD_TOOLS:?}" "${PLATFORM:?}"
B="$ANDROID_NDK_ROOT/toolchains/llvm/prebuilt/linux-x86_64/bin"
export CMAKE_GENERATOR=Ninja
ABIS="${ABIS:-arm64-v8a armeabi-v7a x86_64}"
triple() { case "$1" in arm64-v8a) echo aarch64-linux-android;; armeabi-v7a) echo armv7-linux-androideabi;; x86_64) echo x86_64-linux-android;; *) echo "Невідомий процесор: $1" >&2; exit 1;; esac; }
for a in $ABIS; do
  t="$(triple "$a")"; v="${t//-/_}"; c="$B/${t/armv7-/armv7a-}26-clang"
  export "CC_$v=$c" "CXX_$v=$c++" "AR_$v=$B/llvm-ar" "CARGO_TARGET_${v^^}_LINKER=$c++"
done
NAME=Shybka; ID=dev.bygato.shybka
if [ -n "${KAD:-}" ]; then NAME=Shybka-CAD; ID=dev.bygato.shybka.cad; fi
T="${CARGO_TARGET_DIR:-target}"; O="$T/apk${KAD:+-cad}"; C="${CARGO_TARGET_DIR:-../target}"
for a in $ABIS; do
  t="$(triple "$a")"
  cargo build --release --locked --target "$t" ${KAD:+--features kad}
  # CAD збирається з головного Cargo.toml: там його версії й профіль dist.
  if [ -n "${KAD:-}" ] && [ -z "${CAD:-}" ]; then cargo build -j1 --locked --profile dist --target "$t" --manifest-path ../Cargo.toml --target-dir "$C" -p shybka-cad; fi
done
rm -rf "$O"; mkdir -p "$O/classes"
VER="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
IFS=. read -r a b c <<< "$VER"
# TRIAL=1: пробна версія стає поруч зі звичайною, під іншою назвою.
cp AndroidManifest.xml "$O/"; cp -r res "$O/res"
if [ -n "${KAD:-}" ]; then
  cp -r kad/res/. "$O/res/"
  # Типи CAD-файлів - у ті самі списки, що й решта.
  sed -i '/mimeType="application\/sla"/r kad/types.xml' "$O/AndroidManifest.xml"
fi
# Android шукає крапку зліва направо й не повертається, тож кожна крапка в шляху - окремий зразок. Регістр теж важить.
# `ics` лишаємо календарям.
grep -E '^    \("' ../crates/core/src/formats.rs | { if [ -n "${KAD:-}" ]; then cat; else grep -v ', Cad, '; fi; } | sed 's/.*&\[//' | grep -oE '"[a-z0-9_]+"' | tr -d '"' | grep -vx ics | while read -r e; do
  for x in "$e" "${e^^}"; do p='.*'; for _ in 1 2 3 4 5 6; do echo "                <data android:pathPattern=\"$p\\\\.$x\" />"; p="$p\\\\..*"; done; done
done > "$O/names.xml"
sed -i -e "/<!-- names -->/r $O/names.xml" -e '/<!-- names -->/d' "$O/AndroidManifest.xml"
if [ -n "${TRIAL:-}" ]; then
  ID="$ID.proba"
  sed -i 's/>\(Шибка[^<]*\)</>\1 проба</' "$O/res/values/app.xml"; sed -i 's/>\(Shybka[^<]*\)</>\1 trial</' "$O/res/values-en/app.xml"
fi
sed -i "s/\"dev\.bygato\.shybka\.files\"/\"$ID.files\"/" "$O/AndroidManifest.xml"
"$BUILD_TOOLS/aapt2" compile --dir "$O/res" -o "$O/res.zip"
"$BUILD_TOOLS/aapt2" link -o "$O/raw.apk" -I "$PLATFORM/android.jar" --manifest "$O/AndroidManifest.xml" --rename-manifest-package "$ID" --version-name "$VER" --version-code "$((a * 10000 + b * 100 + c))${BUILD:-00}" "$O/res.zip"
javac -nowarn -Xlint:-options -source 11 -target 11 -classpath "$PLATFORM/android.jar" -d "$O/classes" java/dev/bygato/shybka/*.java
"$BUILD_TOOLS/d8" --release --min-api 26 --lib "$PLATFORM/android.jar" --output "$O" $(find "$O/classes" -name '*.class')
for a in $ABIS; do
  t="$(triple "$a")"; L="$O/lib/$a"; mkdir -p "$L"
  cp "$T/$t/release/libshybka.so" "$L/"
  if [ -n "${KAD:-}" ]; then "$B/llvm-strip" -o "$L/libshybka_cad.so" "${CAD:-$C/$t/dist}${CAD:+/$a}/libshybka_cad.so"; fi
done
(cd "$O" && zip -q -9 raw.apk classes.dex lib/*/*.so)
"$BUILD_TOOLS/zipalign" -f -P 16 4 "$O/raw.apk" "$O/aligned.apk"
if [ -z "${SHYBKA_KEY:-}" ]; then mv "$O/aligned.apk" "$O/$NAME-unsigned.apk"; echo "$O/$NAME-unsigned.apk"; exit; fi
: "${SHYBKA_KEY_PASS:?}"
"$BUILD_TOOLS/apksigner" sign --ks "$SHYBKA_KEY" --ks-pass env:SHYBKA_KEY_PASS --out "$O/$NAME-$VER.apk" "$O/aligned.apk"
"$BUILD_TOOLS/apksigner" verify "$O/$NAME-$VER.apk"
echo "$O/$NAME-$VER.apk"
