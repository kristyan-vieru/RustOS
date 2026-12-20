#!/bin/bash
set -x
SRC=$HOME/rust-win-os-build/iso
OUT=/mnt/rust-win-os/docs-videos/boot-assets
mkdir -p "$OUT"
cp -f "$SRC/live/vmlinuz" "$OUT/vmlinuz"
cp -f "$SRC/live/initrd.img" "$OUT/initrd.img"
cp -f "$SRC/boot/grub/grub.cfg" "$OUT/grub.cfg"
ls -lh "$OUT"
grep "linux /live" "$OUT/grub.cfg"
echo COPY_DONE
