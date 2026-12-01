#!/usr/bin/env bash
set -euo pipefail
set +x
source "$(dirname "$0")/release-common.sh"
default_sdk="$HOME/Library/Android/sdk"
mac_sdk=/Volumes/xt1/plusy/android-sdk
if [[ "$(uname -s)" == Darwin ]]; then
  if [[ -d "$mac_sdk/ndk/28.2.13676358" ]]; then
    default_sdk="$mac_sdk"
  fi
  export JAVA_HOME="${JAVA_HOME:-$(/usr/libexec/java_home -v 17)}"
fi
export ANDROID_HOME="${ANDROID_HOME:-$default_sdk}"
export ANDROID_NDK_HOME="${ANDROID_NDK_HOME:-$ANDROID_HOME/ndk/28.2.13676358}"
build_tools="${MOUSSE_ANDROID_BUILD_TOOLS:-$ANDROID_HOME/build-tools/35.0.0}"
apksigner="$build_tools/apksigner"
case "$(uname -s)" in
  Darwin) ndk_host=darwin-x86_64 ;;
  Linux) ndk_host=linux-x86_64 ;;
  MINGW*|MSYS*) ndk_host=windows-x86_64; apksigner="$apksigner.bat" ;;
  *) exit 1 ;;
esac

bash "$root/scripts/build-android.sh" release
test -s "$root/android/app/build/outputs/mapping/release/mapping.txt"
apk="$root/android/app/build/outputs/apk/release/app-release.apk"
aab="$root/android/app/build/outputs/bundle/release/app-release.aab"
"$apksigner" verify "$apk"
bundle_signature=$(LC_ALL=C "${JAVA_HOME:+$JAVA_HOME/bin/}jarsigner" -verify "$aab")
[[ "$bundle_signature" == *"jar verified."* ]]
# Windows tools end lines with CRLF.
permissions=$("$build_tools/aapt" dump permissions "$apk" | tr -d '\r' |
  sed -n "s/^uses-permission: name='\\([^']*\\)'.*/\\1/p" | LC_ALL=C sort)
expected_permissions=$(printf '%s\n' \
  android.permission.ACCESS_NETWORK_STATE android.permission.CAMERA android.permission.INTERNET \
  android.permission.RECORD_AUDIO work.mousse.mobile.DYNAMIC_RECEIVER_NOT_EXPORTED_PERMISSION)
if [[ "$permissions" != "$expected_permissions" ]]; then
  echo "Unexpected Android release permissions:" >&2
  printf '%s\n' "$permissions" >&2
  exit 1
fi
manifest=$("$build_tools/aapt" dump xmltree "$apk" AndroidManifest.xml | tr -d '\r')
if ! printf '%s\n' "$manifest" | grep -Eq 'android:usesCleartextTraffic[^ ]*=.*0x0$'; then
  echo "Android release must block platform cleartext traffic." >&2
  exit 1
fi
if printf '%s\n' "$manifest" | grep -Eq 'android:debuggable[^ ]*=.*0xffffffff'; then
  echo "Android release must disable debugging." >&2
  exit 1
fi
readelf="$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/$ndk_host/bin/llvm-readelf"
scratch=$(mktemp -d "$out/.android.XXXXXX")
trap 'rm -rf "$scratch"' EXIT
for archive in "$apk" "$aab"; do
  libs=$(unzip -Z1 "$archive" | sed -nE 's|^(.*/)?lib/([^/]+)/libmousse_mobile_core\.so$|\2|p')
  [[ "$libs" == arm64-v8a ]]
  # Name the entry exactly: Git for Windows' unzip does not let * cross a slash.
  entry=$(unzip -Z1 "$archive" | grep -E '(^|/)lib/arm64-v8a/libmousse_mobile_core\.so$')
  unzip -p "$archive" "$entry" > "$scratch/core.so"
  sections=$("$readelf" --sections "$scratch/core.so")
  if [[ "$sections" =~ \.debug_|\.symtab ]]; then
    echo "Android release core still has debug sections or a static symbol table." >&2
    exit 1
  fi
done
cp "$apk" "$out/Mousse.apk"
cp "$aab" "$out/Mousse.aab"
(cd "$out" && shasum -a 256 Mousse.apk Mousse.aab > SHA256SUMS.android)
echo "$out"
