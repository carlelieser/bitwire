#!/bin/bash
# usage: start.sh <vm dir> <setup|test> <vm name>
# Boots a tart guest with no window on the host: screen, keys and pointer go over Virtualization.framework's VNC
# server, whose address tart prints (the harness reads it from <vm dir>/run.log). `test` puts the guest behind
# Softnet with every destination blocked but the host's end of the bridge, so it reaches the host over SSH's
# forwards and nothing else (ADR-0014: host-only network); `setup` is the same, as the base needs no download.
set -eu
V=$1; MODE=$2; NAME=$3
export TART_HOME="$V/tart"
GATEWAY=${TART_GATEWAY:-192.168.64.1}
[ "$MODE" = setup ] || [ "$MODE" = test ] || { echo "mode is setup or test"; exit 2; }
exec tart run --no-graphics --vnc-experimental --no-clipboard --no-audio --no-usb-accessories \
  --net-softnet-block=0.0.0.0/0 --net-softnet-allow="$GATEWAY/32" "$NAME" > "$V/run.log" 2>&1
