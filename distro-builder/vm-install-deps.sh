#!/bin/bash
set -x
export DEBIAN_FRONTEND=noninteractive
sudo apt-get update -y
sudo apt-get install -y --no-install-recommends \
  pkg-config build-essential \
  libxkbcommon-dev libwayland-dev libwayland-bin \
  libgl1-mesa-dev libegl1-mesa-dev libglvnd-dev libopengl-dev \
  libx11-dev libxcursor-dev libxi-dev libxrandr-dev libxinerama-dev libxext-dev \
  libdbus-1-dev libudev-dev mesa-utils \
  debootstrap squashfs-tools xorriso grub2-common grub-pc-bin live-boot
echo "APT_EXIT:$?"
for p in xkbcommon wayland-client egl gl x11 xcursor xi xrandr dbus-1; do
  if pkg-config --exists "$p" 2>/dev/null; then echo "$p: OK $(pkg-config --modversion $p)"; else echo "$p: MISSING"; fi
done
echo INSTALL_DONE
