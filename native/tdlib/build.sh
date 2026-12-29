#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
cache="$PWD/.cache"
version=1.8.72
sha=a985e5dff9303878abcac9262beedcdc3061e5c03bcdcc452f5545b97ab29eab
archive="$cache/td-$version.tar.gz"
src="$cache/td-$version"
build="$cache/build-$version"
cmake=/opt/homebrew/opt/cmake/bin/cmake
openssl=/opt/homebrew/opt/openssl@3

[[ "$(uname -sm)" == "Darwin arm64" && -x "$cmake" && -d "$openssl" ]] || {
    echo "Requires macOS arm64, Homebrew CMake and openssl@3" >&2
    exit 1
}
gperf=$(command -v gperf)
mkdir -p "$cache"
if [[ ! -f "$archive" ]]; then
    curl -q -fL --proto '=https' -o "$archive.part" \
        "https://github.com/tdlib/td/archive/refs/tags/v$version.tar.gz"
    mv "$archive.part" "$archive"
fi
printf '%s  %s\n' "$sha" "$archive" | shasum -a 256 -c -

if [[ ! -d "$src" ]]; then
    # Keep bsdtar's path traversal and symlink protections; never reuse partial trees.
    stage=$(mktemp -d "$cache/unpack.XXXXXXXX")
    /usr/bin/tar -xzf "$archive" -C "$stage" --no-same-owner --no-same-permissions
    mv "$stage/td-$version" "$src"
    rmdir "$stage"
fi

"$cmake" -S "$src" -B "$build" -G "Unix Makefiles" \
    -DCMAKE_OSX_ARCHITECTURES=arm64 -DCMAKE_BUILD_TYPE=Release \
    -DOPENSSL_ROOT_DIR="$openssl" -DGPERF_EXECUTABLE="$gperf"
"$cmake" --build "$build" --target tdjson -j2
test -f "$build/libtdjson.dylib"
printf '%s\n' "$build/libtdjson.dylib"
