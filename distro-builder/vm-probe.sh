#!/bin/bash
export PATH="$HOME/.cargo/bin:$PATH"
echo "=== rustc ==="; rustc --version; cargo --version
echo "=== targets installed ==="; rustup target list --installed 2>&1
echo "=== host ==="; rustc -vV | grep host
echo "=== dev packages ==="
dpkg -l libxkbcommon-dev libwayland-dev libgl1-mesa-dev libegl1-mesa-dev libx11-dev libxcursor-dev pkg-config build-essential 2>&1 | grep -E '^(ii|un|dpkg)'
echo "=== pkg-config probes ==="
for p in xkbcommon wayland-client egl gl x11 xcursor xi xrandr; do
  if pkg-config --exists "$p" 2>/dev/null; then echo "$p: OK ($(pkg-config --modversion $p))"; else echo "$p: MISSING"; fi
done
echo "=== tools ==="; for t in debootstrap mksquashfs xorriso grub-mkrescue apt-get; do printf '%s: ' "$t"; command -v "$t" || echo MISSING; done
echo "=== sudo check ==="; sudo -n true 2>&1; echo "sudo_n_exit:$?"
echo "=== disk ==="; df -h "$HOME" /mnt/rust-win-os | tail -n +2
echo "=== pulsewin cargo registry cache ==="; ls "$HOME/.cargo/registry/cache/"*/ 2>/dev/null | head -5; echo "cache_count:$(ls "$HOME/.cargo/registry/cache/"*/*.crate 2>/dev/null | wc -l)"
echo "=== net debian ==="; timeout 8 bash -c 'cat < /dev/null > /dev/tcp/deb.debian.org/80' && echo NET_OK || echo NET_FAIL
echo "=== PROBE_DONE ==="
