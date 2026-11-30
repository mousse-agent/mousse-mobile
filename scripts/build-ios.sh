#!/usr/bin/env bash
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
out="${MOUSSE_IOS_BUILD_DIR:-$root/build/ios}"
lib=libmousse_mobile_core.a
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$root/build/cargo}"
export IPHONEOS_DEPLOYMENT_TARGET=15.0

mkdir -p "$out"
cd "$root/core"
cargo build --locked --release --features bindgen --bin uniffi-bindgen

profile=release
swift_optimization=(-O)
if [[ "${1:-}" == --debug-simulator ]]; then
  profile=debug
  swift_optimization=(-Onone)
  cargo build --locked --lib --target aarch64-apple-ios-sim
else
  for target in aarch64-apple-ios aarch64-apple-ios-sim; do
    cargo build --locked --release --lib --target "$target"
  done
fi

sim="$CARGO_TARGET_DIR/aarch64-apple-ios-sim/$profile/$lib"
gen="$out/generated"
headers="$out/headers"
framework="$out/MousseMobileCore.xcframework"
app="$out/Mousse.app"
rm -rf "$gen" "$headers" "$framework" "$app"
mkdir -p "$gen" "$headers" "$app"
"$CARGO_TARGET_DIR/release/uniffi-bindgen" generate --library "$sim" --language swift --out-dir "$gen" --no-format
cp "$gen"/*.h "$headers/"
cp "$gen/mousse_mobile_coreFFI.modulemap" "$headers/module.modulemap"
if [[ "$profile" == release ]]; then
  device="$CARGO_TARGET_DIR/aarch64-apple-ios/release/$lib"
  xcodebuild -create-xcframework \
    -library "$device" -headers "$headers" \
    -library "$sim" -headers "$headers" -output "$framework"
fi

terminal="$out/terminal"
bash "$root/scripts/fetch-terminal.sh" ios "$terminal"
term_sources=()
while IFS= read -r file; do term_sources+=("$file"); done < <(
  find "$terminal/SwiftTerm" -name '*.swift'
)
cp "$terminal/SwiftTerm-LICENSE.txt" "$app/"
xcrun -sdk iphonesimulator swiftc \
  -sdk "$(xcrun --sdk iphonesimulator --show-sdk-path)" \
  -target arm64-apple-ios15.0-simulator -parse-as-library \
  -module-name SwiftTerm -emit-module -emit-module-path "$terminal/SwiftTerm.swiftmodule" \
  -emit-library -static "${term_sources[@]}" -o "$terminal/libSwiftTerm.a"

xcrun -sdk iphonesimulator swiftc \
  -sdk "$(xcrun --sdk iphonesimulator --show-sdk-path)" \
  -target arm64-apple-ios15.0-simulator -parse-as-library \
  -module-name Mousse -I "$headers" -I "$terminal" "${swift_optimization[@]}" \
  "$gen/mousse_mobile_core.swift" "$root"/ios/*.swift "$terminal/libSwiftTerm.a" \
  "$sim" -o "$app/Mousse"
cp "$root/ios/Info.plist" "$app/"
if [[ "${MOUSSE_IOS_SKIP_CODESIGN:-0}" != 1 ]]; then
  codesign --force --sign - --timestamp=none "$app"
fi
echo "$app"
