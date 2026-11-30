#!/usr/bin/env bash
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
kind=${1:-debug}
case "$kind" in
  debug) task=assembleDebug ;;
  release)
    set +x
    task=assembleRelease
    export MOUSSE_ANDROID_SIGNING_PROPERTIES="${MOUSSE_ANDROID_SIGNING_PROPERTIES:-/Volumes/xt1/plusy/keys/mousse-mobile-upload.properties}"
    if [[ ! -r "$MOUSSE_ANDROID_SIGNING_PROPERTIES" ]]; then
      echo "Android release signing properties are required." >&2
      exit 1
    fi
    ;;
  *) echo "Usage: $0 [debug|release]" >&2; exit 2 ;;
esac

windows=
case "$(uname -s)" in
  Darwin) ndk_host=darwin-x86_64 ;;
  Linux) ndk_host=linux-x86_64 ;;
  MINGW*|MSYS*) ndk_host=windows-x86_64; windows=1 ;;
  *) echo "Unsupported Android NDK host: $(uname -s)" >&2; exit 1 ;;
esac
export ANDROID_HOME="${ANDROID_HOME:-$HOME/Library/Android/sdk}"
export ANDROID_NDK_HOME="${ANDROID_NDK_HOME:-$ANDROID_HOME/ndk/28.2.13676358}"
if [[ -n "$windows" ]]; then
  # Git Bash on Windows: hand native tools C:/style paths.
  root=$(cygpath -m "$root")
  ANDROID_NDK_HOME=$(cygpath -m "$ANDROID_NDK_HOME")
fi
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$root/build/cargo}"
toolchain="$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/$ndk_host/bin"
out="$root/android/app/build/rust"
lib=libmousse_mobile_core.so
rust_profile=release
cargo_profile=release
if [[ "$kind" == debug ]]; then
  rust_profile=debug
  cargo_profile=dev
fi

cd "$root/core"
cargo build --locked --release --features bindgen --bin uniffi-bindgen
if [[ -n "$windows" ]]; then
  # The NDK's per-target clang wrappers are .cmd files on Windows. cmd.exe cuts
  # long link lines, so link with clang.exe and pass the target ourselves.
  export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$toolchain/clang.exe"
  export CARGO_TARGET_X86_64_LINUX_ANDROID_LINKER="$toolchain/clang.exe"
  export CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS="-Clink-arg=--target=aarch64-linux-android24"
  export CARGO_TARGET_X86_64_LINUX_ANDROID_RUSTFLAGS="-Clink-arg=--target=x86_64-linux-android24"
  export CC_aarch64_linux_android="$toolchain/aarch64-linux-android24-clang.cmd"
  export CC_x86_64_linux_android="$toolchain/x86_64-linux-android24-clang.cmd"
else
  export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$toolchain/aarch64-linux-android24-clang"
  export CARGO_TARGET_X86_64_LINUX_ANDROID_LINKER="$toolchain/x86_64-linux-android24-clang"
  export CC_aarch64_linux_android="$CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER"
  export CC_x86_64_linux_android="$CARGO_TARGET_X86_64_LINUX_ANDROID_LINKER"
fi
export AR_aarch64_linux_android="$toolchain/llvm-ar"
export AR_x86_64_linux_android="$toolchain/llvm-ar"

rm -rf "$out/kotlin" "$out/jniLibs"
build_abi() {
  local target=$1 abi=$2
  cargo build --locked --profile "$cargo_profile" --lib --target "$target"
  mkdir -p "$out/jniLibs/$abi"
  cp "$CARGO_TARGET_DIR/$target/$rust_profile/$lib" "$out/jniLibs/$abi/"
}
build_abi aarch64-linux-android arm64-v8a
if [[ "$kind" == debug ]]; then
  build_abi x86_64-linux-android x86_64
fi
"$CARGO_TARGET_DIR/release/uniffi-bindgen" generate --library "$out/jniLibs/arm64-v8a/$lib" \
  --language kotlin --out-dir "$out/kotlin" --no-format

cd "$root/android"
if [[ "$kind" == release ]]; then
  "$toolchain/llvm-strip" --strip-unneeded "$out/jniLibs/arm64-v8a/$lib"
  # A signing failure may expose private Gradle configuration in its diagnostics.
  if ! ./gradlew --quiet "-Dorg.gradle.jvmargs=-Xmx3g" ":app:$task" :app:bundleRelease >/dev/null 2>&1; then
    echo "Android Gradle release failed. Check the toolchain and signing setup." >&2
    exit 1
  fi
else
  unset MOUSSE_ANDROID_SIGNING_PROPERTIES
  ./gradlew ":app:$task"
fi
echo "$root/android/app/build/outputs/apk/$kind/app-$kind.apk"
