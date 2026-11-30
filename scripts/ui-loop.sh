#!/usr/bin/env bash
# See and drive the app: boot a headless emulator or simulator (or use an attached phone), install the
# latest debug build, walk every screen through mobile-mcp and save pictures and recordings into
# build/ui-loop/<platform>/. Details: docs/agent-ui-loop.md.
#
#   scripts/ui-loop.sh [android|ios] [--device ID] [--paired] [--no-build] [--only REGEX]
#                      [--themes light,dark] [--font 1.6]
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
platform=android
case "${1:-}" in android|ios) platform=$1; shift ;; esac
device="" build=1 walk_args=()
while [[ $# -gt 0 ]]; do
  case "$1" in
    --device) device=$2; shift 2 ;;
    --no-build) build=0; shift ;;
    --paired) walk_args+=(--paired); shift ;;
    --only|--themes|--font) walk_args+=("$1" "$2"); shift 2 ;;
    *) echo "Unknown option: $1" >&2; exit 2 ;;
  esac
done

tools="${MOUSSE_TOOLS:-/Volumes/xt1/plusy/tools}"
export MOBILE_MCP="${MOBILE_MCP:-$tools/mobile-mcp/node_modules/@mobilenext/mobile-mcp/lib/index.js}"
export MOBILECLI_HOME="${MOBILECLI_HOME:-$tools/mobilecli-home}"
export PATH="/opt/homebrew/bin:$HOME/.cargo/bin:$PATH"
if [[ -z "${JAVA_HOME:-}" && -x /usr/libexec/java_home ]]; then export JAVA_HOME=$(/usr/libexec/java_home -v 17); fi
if [[ ! -f "$MOBILE_MCP" ]]; then
  echo "mobile-mcp is missing. Install it once:" >&2
  echo "  npm install --prefix $tools/mobile-mcp @mobilenext/mobile-mcp@1.0.21" >&2
  exit 1
fi
mkdir -p "$MOBILECLI_HOME"
started=$(date +%s)
out="$root/build/ui-loop/$platform"
rm -rf "$out"
mkdir -p "$out"

if [[ "$platform" == android ]]; then
  export ANDROID_HOME="${ANDROID_HOME:-$HOME/Library/Android/sdk}"
  export ANDROID_AVD_HOME="${ANDROID_AVD_HOME:-/Volumes/xt1/plusy/avd}"
  adb="$ANDROID_HOME/platform-tools/adb"
  app=work.mousse.mobile
  if [[ -z "$device" ]]; then
    port="${UI_LOOP_PORT:-5580}"
    serial="emulator-$port"
    avd="${MOUSSE_AVD:-mousse-ui-loop}"
    device="$avd" # mobile-mcp names emulators by their AVD
    if ! "$adb" devices | grep -q "^$serial[[:space:]]*device"; then
      abi=x86_64; [[ "$(uname -m)" == arm64 ]] && abi=arm64-v8a
      if [[ ! -d "$ANDROID_AVD_HOME/$avd.avd" ]]; then
        avdmanager=$(ls -d "$ANDROID_HOME"/cmdline-tools/*/bin/avdmanager | head -1)
        echo no | "$avdmanager" create avd -n "$avd" -d pixel_6 \
          -k "system-images;android-35;google_apis;$abi" -p "$ANDROID_AVD_HOME/$avd.avd" >/dev/null
        # A soft keyboard, so screenshots show the keyboard over the composer.
        printf 'hw.keyboard=no\nhw.gpu.enabled=yes\n' >> "$ANDROID_AVD_HOME/$avd.avd/config.ini"
      fi
      echo "Booting $avd on $serial (headless)…"
      "$ANDROID_HOME/emulator/emulator" -avd "$avd" -port "$port" -no-window -no-audio -no-boot-anim \
        -no-snapshot-save -gpu swiftshader_indirect >"$root/build/ui-loop/emulator.log" 2>&1 &
      "$adb" -s "$serial" wait-for-device
      until [[ "$("$adb" -s "$serial" shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')" == 1 ]]; do sleep 2; done
      "$adb" -s "$serial" shell settings put global window_animation_scale 0
      "$adb" -s "$serial" shell settings put global transition_animation_scale 0
    fi
  fi
  if [[ "$build" == 1 ]]; then
    export ANDROID_NDK_HOME="${ANDROID_NDK_HOME:-/Volumes/xt1/plusy/android-sdk/ndk/28.2.13676358}"
    "$root/scripts/build-android.sh" debug >"$root/build/ui-loop/build.log" 2>&1 \
      || { tail -30 "$root/build/ui-loop/build.log" >&2; exit 1; }
  fi
  install="$root/android/app/build/outputs/apk/debug/app-debug.apk"
else
  if [[ -z "$device" ]]; then
    # Our own simulator, kept in a device set under /Volumes/xt1 rather than the home folder.
    # mobile-mcp only sees the default set, so this one is driven through xcrun simctl: screenshots
    # and recordings, no taps. Pass --device <udid> to use a default-set simulator through mobile-mcp.
    set_dir="${MOUSSE_SIMULATOR_SET:-/Volumes/xt1/plusy/simulators}"
    mkdir -p "$set_dir"
    sim=(xcrun simctl --set "$set_dir")
    name="${MOUSSE_SIMULATOR:-Mousse UI loop}"
    device=$("${sim[@]}" list devices available | sed -n "s/^ *$name (\([0-9A-F-]*\)).*/\1/p" | head -1)
    if [[ -z "$device" ]]; then
      type=$(xcrun simctl list devicetypes | sed -n 's/^iPhone 1[0-9] (\(com\.apple[^)]*\)).*/\1/p' | tail -1)
      device=$("${sim[@]}" create "$name" "$type")
    fi
    "${sim[@]}" boot "$device" 2>/dev/null || true
    "${sim[@]}" bootstatus "$device" -b >/dev/null
    walk_args+=(--simctl "$set_dir")
  fi
  if [[ "$build" == 1 ]]; then
    MOUSSE_IOS_DEMO=1 "$root/scripts/build-ios.sh" --debug-simulator >"$root/build/ui-loop/build.log" 2>&1 \
      || { tail -30 "$root/build/ui-loop/build.log" >&2; exit 1; }
  fi
  install="${MOUSSE_IOS_BUILD_DIR:-$root/build/ios}/Mousse.app"
  app=$(/usr/libexec/PlistBuddy -c 'Print CFBundleIdentifier' "$install/Info.plist")
fi
built=$(date +%s)
echo "Device $device ready and build done in $((built - started)) s"

cd "$root"
node scripts/ui-loop/walk.mjs --platform "$platform" --device "$device" --app "$app" \
  --install "$install" --out "$out" ${walk_args[@]+"${walk_args[@]}"}
echo "Walk took $(($(date +%s) - built)) s; total $(($(date +%s) - started)) s. Open $out/index.html"
