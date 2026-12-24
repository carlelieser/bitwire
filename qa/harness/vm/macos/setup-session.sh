#!/bin/bash
# Boots the base guest itself for hand setup over VNC, under the guest lock and the start gate, and keeps it up
# until <bitwire-qa>/vms/macos/setup.done exists; then shuts it down and frees the lock.
# usage: setup-session.sh <bitwire-qa folder>
set -euo pipefail
Q=$1
HERE=$(cd "$(dirname "$0")" && pwd)
source "$HERE/lib.sh"
V="$Q/vms/macos"
rm -f "$V/setup.done"
take_lock "base setup"
cleanup() {
  tart stop "$BASE" --timeout 60 2>/dev/null || true
  if [ -f "$V/run.pid" ] && kill -0 "$(cat "$V/run.pid")" 2>/dev/null; then kill "$(cat "$V/run.pid")" || true; fi
  log_stop "base setup"
  rm -rf "$Q/vm.lock"
}
trap cleanup EXIT
wait_for_gate "base setup"
"$HERE/start.sh" "$V" setup "$BASE" &
echo $! > "$V/run.pid"
until [ -f "$V/setup.done" ]; do
  kill -0 "$(cat "$V/run.pid")" 2>/dev/null || { echo "the guest ended by itself"; exit 1; }
  sleep 5
done
