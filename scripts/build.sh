#!/usr/bin/env bash
# Builds the Tailcraft helper, then the Pumpkin server and the Tailcraft plugin
# in ONE cargo invocation (so they match), and puts them in dist/.
#
# If the final link runs out of memory, run with CARGO_PROFILE_RELEASE_LTO=thin.
# It applies to both outputs, so they still match.
set -euo pipefail

repo="$(cd "$(dirname "$0")/.." && pwd)"
cd "$repo"

export PATH="$PATH:/usr/local/go/bin"
mkdir -p target/helper dist
(cd helper && CGO_ENABLED=0 go build -trimpath -ldflags="-s -w" \
  -o "$repo/target/helper/tailcraft-helper" ./cmd/tailcraft-helper)
export TAILCRAFT_HELPER_BIN="$repo/target/helper/tailcraft-helper"

# Release outputs always come from target/, whatever the caller set.
CARGO_TARGET_DIR="$repo/target" scripts/cargo.sh build --release -p pumpkin -p tailcraft

cp target/release/pumpkin dist/pumpkin
cp target/release/libtailcraft.so dist/libtailcraft.so
sha256sum dist/pumpkin dist/libtailcraft.so
