#!/usr/bin/env bash
set -euo pipefail

platform=$1
out=$2
case "$platform" in
  ios)
    upstream=migueldeicaza/SwiftTerm
    revision=5d14406844143538cd8f8851d2d8a67c1fe443e5
    ;;
  android)
    upstream=termux/termux-app
    revision=5b657c6adf4304e5198951ce815fe0205dcac29c
    ;;
  *) exit 2 ;;
esac
[[ -f "$out/$revision-v2" ]] && exit 0
mkdir -p "$out"
scratch=$(mktemp -d "$out/source.XXXXXX")
trap 'rm -rf "$scratch"' EXIT
curl -fsSL --retry 3 "https://codeload.github.com/$upstream/tar.gz/$revision" |
  tar -xz -C "$scratch" --strip-components 1
if [[ "$platform" == ios ]]; then
  mkdir -p "$out/SwiftTerm"
  cp -R "$scratch/Sources/SwiftTerm/." "$out/SwiftTerm/"
  cp "$scratch/LICENSE" "$out/SwiftTerm-LICENSE.txt"
  cat >"$out/SwiftTerm/SwiftTermBuildInfo.swift" <<'EOF'
enum SwiftTermBuildInfo {
    static let branch: String? = nil
    static let tag: String? = "v1.20.0"
    static let version = "1.20.0"
}
EOF
else
  mkdir -p "$out/java" "$out/resources/META-INF"
  cp -R "$scratch/terminal-emulator/src/main/java/." "$out/java/"
  cp -R "$scratch/terminal-view/src/main/java/." "$out/java/"
  mkdir -p "$out/res"
  cp -R "$scratch/terminal-view/src/main/res/." "$out/res/"
  find "$out/java" -name '*.java' -exec sed -i.bak 's/import com.termux.view.R;/import work.mousse.mobile.R;/' {} +
  find "$out/java" -name '*.bak' -delete
  # Allow a byte-backed session adapter. It overrides the two methods that use a local PTY.
  sed 's/public final class TerminalSession/public class TerminalSession/' \
    "$scratch/terminal-emulator/src/main/java/com/termux/terminal/TerminalSession.java" \
    >"$out/java/com/termux/terminal/TerminalSession.java"
  cp "$scratch/LICENSE.md" "$out/resources/META-INF/termux-terminal-upstream.md"
  curl -fsSL --retry 3 https://www.apache.org/licenses/LICENSE-2.0.txt \
    >"$out/resources/META-INF/termux-terminal-license.txt"
fi
touch "$out/$revision-v2"
