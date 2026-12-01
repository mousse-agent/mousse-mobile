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

version=$(sed -n 's/^version=//p' "$root/version.properties")
build=$(sed -n 's/^build=//p' "$root/version.properties")
sdk=iphonesimulator
swift_target=arm64-apple-ios15.0-simulator
platform=iPhoneSimulator
profile=release
swift_optimization=(-O)
demo=() with_demo=0
if [[ "${1:-}" == --debug-simulator ]]; then
  profile=debug
  swift_optimization=(-Onone)
  # Debug-only fixture mode for the agent UI loop (docs/agent-ui-loop.md).
  if [[ "${MOUSSE_IOS_DEMO:-0}" == 1 ]]; then with_demo=1 demo=(-D MOUSSE_DEMO "$root"/ios/Demo/*.swift); fi
  cargo build --locked --lib --target aarch64-apple-ios-sim
else
  for target in aarch64-apple-ios aarch64-apple-ios-sim; do
    cargo build --locked --release --lib --target "$target"
  done
fi

sim="$CARGO_TARGET_DIR/aarch64-apple-ios-sim/$profile/$lib"
app_lib="$sim"
if [[ "${1:-}" == --release-device ]]; then
  sdk=iphoneos
  swift_target=arm64-apple-ios15.0
  platform=iPhoneOS
  app_lib="$CARGO_TARGET_DIR/aarch64-apple-ios/release/$lib"
fi
gen="$out/generated"
headers="$out/headers"
framework="$out/MousseMobileCore.xcframework"
app="$out/Mousse.app"
ui="$out/MousseUI"
rm -rf "$gen" "$headers" "$framework" "$app" "$ui"
mkdir -p "$gen" "$headers" "$app" "$ui"
"$CARGO_TARGET_DIR/release/uniffi-bindgen" generate --library "$sim" --language swift --out-dir "$gen" --no-format
cp "$gen"/*.h "$headers/"
cp "$gen/mousse_mobile_coreFFI.modulemap" "$headers/module.modulemap"
if [[ "$profile" == release ]]; then
  device="$CARGO_TARGET_DIR/aarch64-apple-ios/release/$lib"
  xcodebuild -create-xcframework \
    -library "$device" -headers "$headers" \
    -library "$sim" -headers "$headers" -output "$framework"
fi

# The UI library (ios/MousseUI) first, as its own module and static library for the same SDK and target.
xcrun -sdk "$sdk" swiftc \
  -sdk "$(xcrun --sdk "$sdk" --show-sdk-path)" \
  -target "$swift_target" -parse-as-library \
  -module-name MousseUI -emit-module -emit-module-path "$ui/MousseUI.swiftmodule" \
  -emit-library -static "${swift_optimization[@]}" \
  "$root"/ios/MousseUI/Sources/MousseUI/*.swift -o "$ui/libMousseUI.a"
# Then the app on top of it; force_load keeps every conformance in the library linked.
xcrun -sdk "$sdk" swiftc \
  -sdk "$(xcrun --sdk "$sdk" --show-sdk-path)" \
  -target "$swift_target" -parse-as-library \
  -module-name Mousse -I "$headers" -I "$ui" "${swift_optimization[@]}" \
  "$gen/mousse_mobile_core.swift" "$root"/ios/*.swift ${demo[@]+"${demo[@]}"} \
  -Xlinker -force_load -Xlinker "$ui/libMousseUI.a" "$app_lib" -o "$app/Mousse"
cp "$root/ios/Info.plist" "$app/"
cp -R "$root/assets/bot-faces" "$app/"
if [[ "$with_demo" == 1 ]]; then cp -R "$root/fixtures/demo" "$app/"; fi
cp -R "$root/assets/fonts" "$app/"
cp -R "$root/assets/licenses" "$app/"
plutil -replace CFBundleShortVersionString -string "$version" "$app/Info.plist"
plutil -replace CFBundleVersion -string "$build" "$app/Info.plist"
plutil -replace CFBundleSupportedPlatforms.0 -string "$platform" "$app/Info.plist"
xcrun actool "$root/ios/Assets.xcassets" --compile "$app" \
  --platform "$sdk" --target-device iphone --minimum-deployment-target 15.0 \
  --app-icon AppIcon --output-partial-info-plist "$out/icons.plist"
plutil -extract CFBundleIcons xml1 -o "$out/bundle-icons.plist" "$out/icons.plist"
plutil -insert CFBundleIcons -xml "$(cat "$out/bundle-icons.plist")" "$app/Info.plist"
if [[ "${MOUSSE_IOS_SKIP_CODESIGN:-0}" != 1 ]]; then
  codesign --force --sign - --timestamp=none "$app"
fi
echo "$app"
