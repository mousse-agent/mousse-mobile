# Sourced by the release entry points.
root=$(cd "$(dirname "$0")/.." && pwd)
version=$(sed -n 's/^version=//p' "$root/version.properties")
build=$(sed -n 's/^build=//p' "$root/version.properties")
if [[ ! "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ || ! "$build" =~ ^[1-9][0-9]*$ ]]; then
  echo "Set a valid version and build in version.properties." >&2
  exit 1
fi
out="${MOUSSE_RELEASE_DIR:-/Volumes/xt1/plusy/release}/$version"
mkdir -p "$out"
