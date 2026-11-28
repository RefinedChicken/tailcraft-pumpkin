#!/usr/bin/env bash
# Runs a throwaway Pumpkin server from dist/ in testserver/, on port 25570, with
# the Tailcraft plugin. Separate from the Crafty server; safe to delete.
#
#   scripts/testserver.sh start [pumpkin.toml]
#       Starts in the background; log in testserver/server.log. The first start
#       needs an existing pumpkin.toml to copy (for example your real server's);
#       the copy is changed to port 25570 with Bedrock, telemetry and the update
#       checker off.
#   scripts/testserver.sh cmd <...>  # sends a console command, e.g. "tailcraft address"
#   scripts/testserver.sh stop       # sends "stop" and waits
set -euo pipefail

repo="$(cd "$(dirname "$0")/.." && pwd)"
dir="$repo/testserver"

case "${1:-}" in
start)
  mkdir -p "$dir/plugins"
  cp "$repo/dist/pumpkin" "$dir/pumpkin"
  cp "$repo/dist/libtailcraft.so" "$dir/plugins/libtailcraft.so"
  echo "eula=true" > "$dir/eula.txt"
  if [ ! -f "$dir/pumpkin.toml" ]; then
    template=${2:?first start needs a pumpkin.toml to copy: $0 start <path>}
    # Same settings as the real server, but its own port and nothing else listening.
    sed -e 's/^address = "0.0.0.0:25565"/address = "0.0.0.0:25570"/' \
      -e '/^\[networking.bedrock\]/,/^\[/ s/^enabled = true/enabled = false/' \
      -e '/^\[networking.bedrock.nethernet\]/,/^\[/ s/^enabled = true/enabled = false/' \
      -e '/^\[update_checker\]/,/^\[/ s/^enabled = true/enabled = false/' \
      -e '/^\[telemetry\]/,/^\[/ s/^enabled = true/enabled = false/' \
      -e 's/^motd = .*/motd = "Tailcraft test server"/' \
      "$template" > "$dir/pumpkin.toml"
  fi
  rm -f "$dir/console"
  mkfifo "$dir/console"
  cd "$dir"
  # Holding the FIFO open read-write keeps the server's stdin from hitting EOF.
  nohup bash -c 'exec 3<>console; exec ./pumpkin <&3' > server.log 2>&1 &
  echo $! > pid
  echo "started (pid $(cat pid)); log: $dir/server.log"
  ;;
cmd)
  shift
  echo "$*" > "$dir/console"
  ;;
stop)
  echo stop > "$dir/console"
  pid=$(cat "$dir/pid")
  for _ in $(seq 60); do kill -0 "$pid" 2>/dev/null || { echo stopped; exit 0; }; sleep 1; done
  echo "server did not stop within 60 s" >&2
  exit 1
  ;;
*)
  echo "usage: $0 start|cmd <command>|stop" >&2
  exit 2
  ;;
esac
