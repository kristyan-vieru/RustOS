#!/bin/bash
CHROOT=$HOME/rust-win-os-build/chroot
echo "=== xsessions ==="; ls "$CHROOT/usr/share/xsessions/" 2>&1
echo "=== wayland-sessions ==="; ls "$CHROOT/usr/share/wayland-sessions/" 2>&1
echo "=== sddm conf ==="; cat "$CHROOT/etc/sddm.conf.d/autologin.conf" 2>&1; ls "$CHROOT/etc/sddm.conf.d/" 2>&1
echo "=== sddm default session config ==="; grep -iE 'session|autologin|displayserver' "$CHROOT/etc/sddm.conf" 2>/dev/null | head; strings "$CHROOT/usr/bin/sddm" 2>/dev/null | grep -i 'plasma' | head -3
echo "=== rustwin home ==="; ls -la "$CHROOT/home/rustwin/" 2>&1 | head -20
echo "=== rustwin .config ==="; ls -la "$CHROOT/home/rustwin/.config/" 2>&1 | head -20
echo "=== rustwin autostart ==="; ls -la "$CHROOT/home/rustwin/.config/autostart/" 2>&1
echo "=== skel ==="; ls -laR "$CHROOT/etc/skel/" 2>&1 | head -30
echo "=== pulsewin ==="; ls -la "$CHROOT/usr/local/bin/pulsewin"; ls "$CHROOT/usr/share/applications/" | grep -i pulse
echo "=== xbindkeys bin ==="; ls -la "$CHROOT/usr/bin/xbindkeys" 2>&1
echo "=== sddm enabled? ==="; ls -la "$CHROOT/etc/systemd/system/display-manager.service" 2>&1
echo CHROOT_INSPECT_DONE
