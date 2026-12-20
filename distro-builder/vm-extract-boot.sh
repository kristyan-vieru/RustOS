#!/bin/bash
# Extract kernel/initrd from ISO for direct QEMU diagnostic boot
set -x
ISO=/mnt/rust-win-os/distro-builder/output/rust-win-os.iso
OUT=/mnt/rust-win-os/docs-videos/boot-assets
mkdir -p "$OUT"
xorriso -osirrox on -indev "$ISO" -extract /live/vmlinuz "$OUT/vmlinuz" -extract /live/initrd.img "$OUT/initrd.img" -extract /boot/grub/grub.cfg "$OUT/grub.cfg" 2>&1 | tail -5
ls -lh "$OUT"
cat "$OUT/grub.cfg"
# check initramfs contents for live-boot scripts + squashfs zstd support hints
mkdir -p /tmp/ird && cd /tmp/ird && zcat "$OUT/initrd.img" 2>/dev/null | cpio -idmv 2>/dev/null | grep -iE 'live|scripts/' | head -20
ls scripts/ 2>/dev/null; ls conf/conf.d/ 2>/dev/null | head
grep -r "boot=live" scripts/ 2>/dev/null | head -3
echo EXTRACT_DONE
