#!/usr/bin/env bash
# Pings a Minecraft server through its Tailcraft address, the way the client mod
# does: `tailcraft-helper join` opens a loopback port into the tunnel, then a
# status handshake goes through it. Prints the status JSON; exits 0 if it
# looks like a server status.
#
#   scripts/tunnel-ping.sh tc...
set -euo pipefail

repo="$(cd "$(dirname "$0")/.." && pwd)"
address=${1:?usage: $0 <tailcraft address>}
work=$(mktemp -d)
trap 'kill "$keep" 2>/dev/null || true; rm -rf "$work"' EXIT

mkfifo "$work/in"
sleep 600 > "$work/in" &   # keeps the helper's stdin open; it exits on EOF
keep=$!
"$repo/target/helper/tailcraft-helper" join --address "$address" < "$work/in" > "$work/events" 2> "$work/helper.log" &

port=""
for _ in $(seq 300); do
  port=$(sed -n 's/.*"type":"ready".*"address":"127\.0\.0\.1:\([0-9]*\)".*/\1/p' "$work/events")
  [ -n "$port" ] && break
  if grep -q '"type":"error"' "$work/events"; then cat "$work/events" >&2; exit 1; fi
  sleep 0.1
done
[ -n "$port" ] || { echo "helper not ready" >&2; exit 1; }

# Handshake (protocol 0, host "localhost", port 25565, next state status), then status request.
status=$(printf '\x0f\x00\x00\x09localhost\x63\xdd\x01\x01\x00' | nc -q 3 -w 20 127.0.0.1 "$port" | tr -cd '[:print:]')
echo "$status"
case "$status" in *'"version"'*) exit 0 ;; *) exit 1 ;; esac
