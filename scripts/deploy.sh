#!/usr/bin/env bash
# Installs a Tailcraft for Pumpkin release into a Pumpkin server folder: the
# release's Pumpkin binary (under the server's existing binary name) and the
# plugin. Stop the server first; this script refuses to touch a running one.
#
#   scripts/deploy.sh <release tag> <server folder> <binary name>
#   e.g. scripts/deploy.sh v0.1.0 /path/to/crafty/servers/<id> pumpkin-X64-v3-Linux
#
# The replaced binary is kept as <binary name>.prev, and the very first one as
# <binary name>.orig. New files get the server folder's owner (crafty, under
# Crafty Controller).
set -euo pipefail

repo_slug=RefinedChicken/tailcraft-pumpkin
tag=${1:?usage: $0 <release tag> <server folder> <binary name>}
dir=$(cd "${2:?usage: $0 <release tag> <server folder> <binary name>}" && pwd)
bin=${3:?usage: $0 <release tag> <server folder> <binary name>}
target="$dir/$bin"

[ -f "$target" ] || { echo "No server binary at $target" >&2; exit 1; }

# Refuse while the server runs: replacing a running binary and plugin is how
# you end up with a mismatched pair.
for exe in /proc/[0-9]*/exe; do
  if [ "$(readlink "$exe" 2>/dev/null)" = "$target" ]; then
    echo "The server is running (pid $(basename "$(dirname "$exe")")). Stop it first." >&2
    exit 1
  fi
done

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
base="https://github.com/$repo_slug/releases/download/$tag"
for f in pumpkin libtailcraft.so SHA256SUMS; do
  curl -fsSL --retry 3 -o "$work/$f" "$base/$f"
done
(cd "$work" && sha256sum -c SHA256SUMS)

owner=$(stat -c %U:%G "$dir")
[ -e "$target.orig" ] || cp -p "$target" "$target.orig"
cp -p "$target" "$target.prev"
install -m 755 -o "${owner%:*}" -g "${owner#*:}" "$work/pumpkin" "$target"
install -d -o "${owner%:*}" -g "${owner#*:}" "$dir/plugins"
install -m 755 -o "${owner%:*}" -g "${owner#*:}" "$work/libtailcraft.so" "$dir/plugins/libtailcraft.so"

echo "Installed $tag into $dir:"
echo "  $bin (previous one kept as $bin.prev)"
echo "  plugins/libtailcraft.so"
echo "Start the server; the Tailcraft address is printed in the console."
