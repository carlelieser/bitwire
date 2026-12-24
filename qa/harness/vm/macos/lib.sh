#!/bin/bash
# Shared by the macOS guest scripts: where QA's tart files live, the guest lock (A-107) and the start gate (A-112).
# usage: source lib.sh   (expects Q, the bitwire-qa folder)
export TART_HOME="$Q/vms/macos/tart"
BASE=bitwire-macos-base
LOAD_LOG="$Q/vms/macos/host-load.log"

load() { # CPU in use (100 - idle, second sample) and memory free, both in percent
  local idle free
  idle=$(top -l 2 -s 5 -n 0 | grep "CPU usage" | tail -1 | sed -E 's/.* ([0-9.]+)% idle.*/\1/')
  free=$(memory_pressure | sed -nE 's/.*free percentage: ([0-9]+)%.*/\1/p')
  echo "$(echo "100 - $idle" | bc) $free"
}

take_lock() { # $1: what the guest is for
  local waited=0 # gives up after 2 hours: a crashed run's lock would otherwise hold every later one
  until mkdir "$Q/vm.lock" 2>/dev/null; do
    if (( waited >= 7200 )); then echo "vm.lock still held after 2 h by: $(cat "$Q/vm.lock/owner" 2>/dev/null)" >&2; exit 1; fi
    echo "vm.lock is held; waiting"; sleep 20; waited=$((waited + 20))
  done
  echo "macos $$ $1" > "$Q/vm.lock/owner"
}

wait_for_gate() { # $1: what the guest is for
  local cpu free
  while :; do
    read -r cpu free < <(load)
    if [ "$(echo "$cpu <= 50" | bc)" = 1 ] && [ "$free" -ge 10 ]; then break; fi
    echo "$(date -u +%FT%TZ) start held ($1) · CPU in use $cpu % · memory free $free %" >> "$LOAD_LOG"
    sleep 30
  done
  echo "$(date -u +%FT%TZ) guest start ($1) · CPU in use $cpu % · memory free $free %" >> "$LOAD_LOG"
}

log_stop() { # $1: what the guest was for
  echo "$(date -u +%FT%TZ) guest stop ($1) · $(load | awk '{print "CPU in use "$1" % · memory free "$2" %"}')" >> "$LOAD_LOG"
}

check_disk() { # refuses below the 40 GB floor (A-51)
  local free
  free=$(df -g / | awk 'NR==2 {print $4}')
  [ "$free" -ge "$1" ] || { echo "only $free GB free; $1 GB needed to stay above the 40 GB floor"; exit 1; }
}
