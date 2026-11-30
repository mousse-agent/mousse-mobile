#!/usr/bin/env bash
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
out="$root/build/ios"
lib=libmousse_mobile_core.a
export CARGO_TARGET_DIR="$root/build/cargo"
export IPHONEOS_DEPLOYMENT_TARGET=15.0

mkdir -p "$out"
cd "$root/core"
cargo build --locked --release --features bindgen --bin uniffi-bindgen
for target in aarch64-apple-ios aarch64-apple-ios-sim; do
  cargo build --locked --release --lib --target "$target"
done

device="$CARGO_TARGET_DIR/aarch64-apple-ios/release/$lib"
sim="$CARGO_TARGET_DIR/aarch64-apple-ios-sim/release/$lib"
gen="$out/generated"
headers="$out/headers"
framework="$out/MousseMobileCore.xcframework"
app="$out/Mousse.app"
rm -rf "$gen" "$headers" "$framework" "$app"
mkdir -p "$gen" "$headers" "$app"
"$CARGO_TARGET_DIR/release/uniffi-bindgen" generate --library "$sim" --language swift --out-dir "$gen" --no-format
cp "$gen"/*.h "$headers/"
cp "$gen/mousse_mobile_coreFFI.modulemap" "$headers/module.modulemap"
xcodebuild -create-xcframework \
  -library "$device" -headers "$headers" \
  -library "$sim" -headers "$headers" -output "$framework"

slice="$framework/ios-arm64-simulator"
xcrun -sdk iphonesimulator swiftc \
  -sdk "$(xcrun --sdk iphonesimulator --show-sdk-path)" \
  -target arm64-apple-ios15.0-simulator -parse-as-library \
  -module-name Mousse -I "$slice/Headers" \
  "$gen/mousse_mobile_core.swift" "$root/ios/MousseApp.swift" "$root/ios/Keys.swift" \
  "$slice/$lib" -o "$app/Mousse"
cp "$root/ios/Info.plist" "$app/"
codesign --force --sign - --timestamp=none "$app"
echo "$app"
