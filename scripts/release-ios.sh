#!/usr/bin/env bash
set -euo pipefail
source "$(dirname "$0")/release-common.sh"
profile="${MOUSSE_IOS_PROFILE:-}"
identity="${MOUSSE_IOS_IDENTITY:-}"
if [[ -n "$profile" && -z "$identity" || -z "$profile" && -n "$identity" ]]; then
  echo "Set both MOUSSE_IOS_PROFILE and MOUSSE_IOS_IDENTITY (certificate SHA-1), or leave both unset." >&2
  exit 1
fi

work=$(mktemp -d "$out/.ios.XXXXXX")
trap 'rm -rf "$work"' EXIT
app_dir="$work/build"
MOUSSE_IOS_BUILD_DIR="$app_dir" MOUSSE_IOS_SKIP_CODESIGN=1 \
  bash "$root/scripts/build-ios.sh" --release-device
archive="$work/Mousse.xcarchive"
apps="$archive/Products/Applications"
mkdir -p "$apps"
app="$apps/Mousse.app"
mv "$app_dir/Mousse.app" "$app"
xcrun strip -S "$app/Mousse"
python3 "$root/scripts/ios-release-metadata.py" "$app/Info.plist" \
  "$archive/Info.plist" "$profile" "$identity" "$work/entitlements.plist"

archives=(Mousse-unsigned.xcarchive.zip)
if [[ -n "$profile" ]]; then
  cp "$profile" "$app/embedded.mobileprovision"
  codesign --force --sign "$identity" --entitlements "$work/entitlements.plist" --timestamp=none "$app"
  codesign --verify --strict "$app"
  mkdir "$work/Payload"
  ditto "$app" "$work/Payload/Mousse.app"
  ditto -c -k --keepParent "$work/Payload" "$work/Mousse.ipa"
  archives=(Mousse.xcarchive.zip Mousse.ipa)
fi
ditto -c -k --keepParent "$archive" "$work/${archives[0]}"
(cd "$work" && shasum -a 256 "${archives[@]}" > SHA256SUMS.ios)
mv "${archives[@]/#/$work/}" "$work/SHA256SUMS.ios" "$out/"
echo "$out"
