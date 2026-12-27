#!/usr/bin/env bash
# Only used in a disposable build checkout.
set -Eeuo pipefail
cd "$(dirname "$0")/.."
source scripts/release-version.sh
version=$(release_version "$@")
for file in Cargo.toml Cargo.lock; do
  awk -v version="$version" '
    /^\[/ { judge = 0 }
    /^name = "judge"$/ { judge = 1 }
    judge && /^version = / { $0 = "version = \"" version "\""; count++ }
    { print }
    END { if (count != 1) exit 1 }
  ' "$file" > "$file.new"
  mv "$file.new" "$file"
done
