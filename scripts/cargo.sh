#!/usr/bin/env bash
# Runs cargo inside Pumpkin's workspace with our crates added as members, so the
# Pumpkin server and the Tailcraft plugin share one lock file, one feature
# resolution and one set of compiler flags. A native Pumpkin plugin only works
# when it matches the server binary exactly; building both in one invocation is
# how we guarantee that.
#
# Usage: scripts/cargo.sh <cargo arguments...>
set -euo pipefail

repo="$(cd "$(dirname "$0")/.." && pwd)"
pumpkin="$repo/pumpkin"

# pumpkin-core's build script watches ../../.git/HEAD. In a submodule,
# pumpkin/.git is a file ("gitdir: ..."), so that path never exists and Cargo
# treats pumpkin-core, and everything built on it, as dirty on every build.
# Moving the submodule's git directory into pumpkin/.git (git's older submodule
# layout, still supported) makes the path real and incremental builds work.
if [ -f "$pumpkin/.git" ]; then
  gitdir=$(git -C "$pumpkin" rev-parse --absolute-git-dir)
  rm "$pumpkin/.git"
  mv "$gitdir" "$pumpkin/.git"
  git config --file "$pumpkin/.git/config" --unset core.worktree || true
fi

# Start from the pinned Cargo.toml every time, then add our crates.
git -C "$pumpkin" checkout -- Cargo.toml
restore() { git -C "$pumpkin" checkout -- Cargo.toml; }
trap restore EXIT
trap 'restore; exit 130' INT TERM HUP

members='    "../crates/tailcraft-host",'
if [ -f "$repo/crates/tailcraft/Cargo.toml" ]; then
  members="$members"$'\n''    "../crates/tailcraft",'
fi
awk -v add="$members" '{ print } /^members = \[/ && !done { print add; done = 1 }' \
  "$pumpkin/Cargo.toml" > "$pumpkin/Cargo.toml.tmp"
mv "$pumpkin/Cargo.toml.tmp" "$pumpkin/Cargo.toml"

# shellcheck source=/dev/null
. "$HOME/.cargo/env"
# Pinned explicitly: Pumpkin's rust-toolchain.toml says "stable", which would
# drift, and only applies when cargo runs from inside pumpkin/.
export RUSTUP_TOOLCHAIN=1.99.1
export RUSTFLAGS="-C target-cpu=x86-64-v3"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$repo/target}"

# This machine also runs the live Minecraft server. If memory runs out, the
# kernel should kill the build, not the server.
echo 1000 > /proc/self/oom_score_adj 2>/dev/null || true

sub=$1
shift
nice -n 19 cargo "$sub" --manifest-path "$pumpkin/Cargo.toml" "$@"
