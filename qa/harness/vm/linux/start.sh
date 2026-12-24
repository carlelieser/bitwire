#!/bin/sh
# usage: start.sh <vm dir> <provision|test> <ssh port> <fixture port>
set -eu
V=$1; MODE=$2; SSHP=$3; FXP=${4:-0}
if [ "$MODE" = provision ]; then
  NET="user,id=n0,hostfwd=tcp:127.0.0.1:$SSHP-:22"
else
  NET="user,id=n0,restrict=on,hostfwd=tcp:127.0.0.1:$SSHP-:22,guestfwd=tcp:10.0.2.100:8080-cmd:/usr/bin/nc 127.0.0.1 $FXP"
fi
SEED=""
[ -f "$V/seed.iso" ] && [ "$MODE" = provision ] && SEED="-drive file=$V/seed.iso,format=raw,if=virtio,readonly=on"
exec qemu-system-aarch64 -machine virt -accel hvf -cpu host -smp 4 -m 8192 \
  -drive if=pflash,format=raw,readonly=on,file=/opt/homebrew/share/qemu/edk2-aarch64-code.fd \
  -drive if=pflash,format=raw,file="$V/vars.fd" \
  -drive file="$V/disk.qcow2",format=qcow2,if=virtio,cache=writethrough $SEED \
  -netdev "$NET" -device virtio-net-pci,netdev=n0 \
  -object filter-dump,id=dump0,netdev=n0,file="$V/net.pcap" \
  -device virtio-gpu-pci,xres=1440,yres=900 -device qemu-xhci -device usb-kbd -device usb-tablet \
  -display none -qmp unix:"$V/qmp.sock",server=on,wait=off \
  -device virtio-serial-pci -chardev socket,id=qga0,path="$V/qga.sock",server=on,wait=off \
  -device virtserialport,chardev=qga0,name=org.qemu.guest_agent.0 \
  -serial file:"$V/serial.log" -monitor none
