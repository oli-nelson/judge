#!/usr/bin/env bash
set -Eeuo pipefail
cd "$(dirname "$0")/.."
source scripts/release-version.sh
[[ $# == 2 ]] || { echo 'Usage: package-release.sh <version> <platform>' >&2; exit 1; }
version=$(release_version "$1")
platform=$2
binary=judge
case "$platform" in
  macos-x64) target=x86_64-apple-darwin ;;
  macos-arm64) target=aarch64-apple-darwin ;;
  linux-x64) target=x86_64-unknown-linux-gnu ;;
  windows-x64) target=x86_64-pc-windows-msvc; binary=judge.exe ;;
  *) echo 'error: unsupported release platform' >&2; exit 1 ;;
esac
dir="target/$target/release"
[[ -s "$dir/$binary" ]] || { echo "error: missing $dir/$binary" >&2; exit 1; }
mkdir -p artifacts/release
archive="artifacts/release/judge-$version-$platform.tar.gz"
tar -czf "$archive" LICENSE -C "$dir" "$binary"
[[ $(tar -tzf "$archive") == "$(printf 'LICENSE\n%s' "$binary")" ]]
