#!/bin/bash
echo "=== id ==="; id; groups
echo "=== sudo -n -l ==="; sudo -n -l 2>&1 | head -20
echo "=== runtimes ==="; for t in lxc lxd docker podman nerdctl; do printf '%s: ' "$t"; command -v "$t" || echo missing; done
echo "=== lxd service ==="; systemctl is-active lxd 2>&1; systemctl is-active snap.lxd.daemon 2>&1; ls -ld /var/lib/lxd 2>&1; ls /snap/bin 2>/dev/null | head
echo "=== pkexec ==="; command -v pkexec; systemctl is-active polkit 2>&1
echo "=== apt sources ==="; grep -rh '^deb' /etc/apt/sources.list /etc/apt/sources.list.d/ 2>/dev/null | head -5
echo "=== glibc ==="; ldd --version | head -1
echo "=== PROBE2_DONE ==="
