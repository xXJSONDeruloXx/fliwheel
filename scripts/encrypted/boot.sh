#!/usr/bin/env bash
# Boot the iPod Clickwheel Games Preservation Project VM under QEMU on Windows.
#
#   QEMU_DIR   folder holding qemu-system-x86_64.exe and share/edk2-*.fd   (default C:/Program Files/qemu)
#   VM_DISK    qcow2 to boot — use an overlay so the preserved image is never written
#              (qemu-img create -f qcow2 -F qcow2 -b <the .utm Data qcow2> overlay.qcow2)
#   VM_VARS    writable copy of share/edk2-i386-vars.fd
#   ACCEL      tcg,thread=multi (WHPX hangs in OVMF on this firmware)      SMP, MEM as usual
#   EXTRA      more QEMU args, e.g. the fake iPod:
#              -chardev socket,id=ipod,host=127.0.0.1,port=47555,reconnect-ms=2000
#              -device usb-redir,chardev=ipod,id=ipodusb,bus=xhci.0
#
# The guest spoofs the identity FairPlay derives its machine key from at every boot
# (C:\Shared Resources\SpoofQEMU.reg), so any QEMU CPU model keeps the accounts authorised.
# Networking is off on purpose: the preservation README warns that iTunes' online checks can
# de-authorise. QMP is on 127.0.0.1:47444 (scripts/encrypted/qmp.py), VNC on :7.
Q=${QEMU_DIR:-"C:/Program Files/qemu"}
ACCEL=${ACCEL:-tcg,thread=multi}
exec "$Q/qemu-system-x86_64.exe" \
  -name ipodvm \
  -machine q35 -accel $ACCEL \
  -cpu ${CPU:-qemu64} -smp ${SMP:-4} -m ${MEM:-4096} \
  -drive if=pflash,format=raw,readonly=on,file="$Q/share/edk2-x86_64-code.fd" \
  -drive if=pflash,format=raw,file="${VM_VARS:?set VM_VARS}" \
  -drive file="${VM_DISK:?set VM_DISK}",if=none,id=sys,format=qcow2 \
  -device ide-hd,drive=sys,bus=ide.0 \
  -device qemu-xhci,id=xhci -device usb-tablet,bus=xhci.0 \
  -device virtio-vga -display ${DISPLAY_MODE:-none} -vnc 127.0.0.1:7 \
  -audiodev dsound,id=snd0 -device ich9-intel-hda -device hda-duplex,audiodev=snd0 \
  -rtc base=localtime \
  -nic none \
  -qmp tcp:127.0.0.1:47444,server,nowait \
  $EXTRA
