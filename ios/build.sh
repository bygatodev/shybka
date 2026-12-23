#!/usr/bin/env bash
# Збирає Шибку для iPhone та iPad на Mac: `ios/build.sh` - непідписаний .ipa, `ios/build.sh sim` - .app для симулятора.
# Потрібні: Xcode, Rust із ціллю aarch64-apple-ios (для симулятора aarch64-apple-ios-sim або x86_64-apple-ios), CMake, Ninja.
# Непідписаний .ipa підписує своїм Apple ID програма, якою його ставлять: AltStore, SideStore чи Sideloadly.
set -euo pipefail
cd "$(dirname "$0")"
export IPHONEOS_DEPLOYMENT_TARGET=14.0 CMAKE_GENERATOR=Ninja
if [ "${1:-}" = sim ]; then
  SDK=iphonesimulator
  if [ "$(uname -m)" = arm64 ]; then TARGET=aarch64-apple-ios-sim TRIPLE=arm64-apple-ios14.0-simulator; else TARGET=x86_64-apple-ios TRIPLE=x86_64-apple-ios14.0-simulator; fi
else TARGET=aarch64-apple-ios SDK=iphoneos TRIPLE=arm64-apple-ios14.0; fi
cargo build --release --locked --target "$TARGET"
T="${CARGO_TARGET_DIR:-target}"; O="$T/app-$SDK"; A="$O/Payload/Shybka.app"
rm -rf "$O"; mkdir -p "$A"
xcrun --sdk "$SDK" clang -target "$TRIPLE" -fobjc-arc -O2 -Wall -Wno-deprecated-declarations app/main.m "$T/$TARGET/release/libshybka.a" -lc++ -dead_strip \
  -framework UIKit -framework Foundation -framework QuartzCore -framework OpenGLES -framework CoreGraphics -framework Security -framework UniformTypeIdentifiers -o "$A/shybka"
strip -x "$A/shybka"
VER="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"; IFS=. read -r a b c <<< "$VER"
python3 ../apple/plist.py ios "$VER" "$((a * 10000 + b * 100 + c))" "$O/Info.plist"
mkdir -p "$O/Assets.xcassets/AppIcon.appiconset"
cp ../apple/icon-ios.png "$O/Assets.xcassets/AppIcon.appiconset/icon.png"
echo '{"info":{"author":"xcode","version":1}}' > "$O/Assets.xcassets/Contents.json"
echo '{"images":[{"filename":"icon.png","idiom":"universal","platform":"ios","size":"1024x1024"}],"info":{"author":"xcode","version":1}}' > "$O/Assets.xcassets/AppIcon.appiconset/Contents.json"
xcrun actool "$O/Assets.xcassets" --compile "$A" --platform "$SDK" --minimum-deployment-target 14.0 --target-device iphone --target-device ipad --app-icon AppIcon --output-partial-info-plist "$O/icon.plist" >/dev/null
/usr/libexec/PlistBuddy -c "Merge $O/icon.plist" "$O/Info.plist"
plutil -convert binary1 -o "$A/Info.plist" "$O/Info.plist"
cp ../LICENSE ../NOTICE ../LICENSES.txt "$A/"
if [ "$SDK" = iphonesimulator ]; then codesign --force --sign - "$A"; echo "$A"; else (cd "$O" && zip -qr "Shybka-$VER.ipa" Payload); ls -la "$O"/*.ipa; fi
