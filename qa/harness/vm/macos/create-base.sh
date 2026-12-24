#!/bin/bash
# Creates the macOS base guest from Apple's latest supported restore image (ADR-0014, A-51: tart).
# usage: create-base.sh <bitwire-qa folder>
# The image comes from Apple and Virtualization.framework restores only an image Apple signed; its
# SHA-256 is written beside it. Setup Assistant is then walked by hand over VNC (README.md).
set -euo pipefail
Q=$1
source "$(dirname "$0")/lib.sh"
mkdir -p "$TART_HOME"
check_disk 90
take_lock "create base"
trap 'log_stop "create base"; rm -rf "$Q/vm.lock"' EXIT
wait_for_gate "create base"
tart create --from-ipsw latest --disk-size 60 "$BASE"
for image in "$TART_HOME"/cache/IPSWs/*.ipsw; do shasum -a 256 "$image" | tee "$image.sha256"; done
tart set "$BASE" --cpu 4 --memory 8192 --display 1440x900
tart get "$BASE"
