#!/bin/bash
# RustOS - Milestone 3 live ISO builder
# Runs INSIDE the Ubuntu build VM (via SSH per .kilocode/rules.md).
# Pipeline: debootstrap Debian bookworm -> chroot install KDE Plasma ->
# build pulsewin + rustos-files + rustos-pad + rustos-term INSIDE the bookworm chroot (glibc 2.36) ->
# live-boot squashfs -> GRUB ISO.
#
# Usage (in VM):  bash /mnt/rust-win-os/distro-builder/build-iso.sh
# Env overrides:  CLEAN=1 (wipe work dir)  RUSTWIN_WORK=/path  RUSTWIN_SHARED=/mnt/rust-win-os
set -euo pipefail

if [ "$(id -u)" -ne 0 ]; then
  echo "[build-iso] re-exec with sudo..."
  exec sudo -E bash "$0" "$@"
fi

SHARED="${RUSTWIN_SHARED:-/mnt/rust-win-os}"
PULSEWIN_SRC="$SHARED/apps/pulsewin"
RUSTOS_FILES_SRC="$SHARED/apps/rustos-files"
RUSTOS_PAD_SRC="$SHARED/apps/rustos-pad"
RUSTOS_TERM_SRC="$SHARED/apps/rustos-term"
RUN_USER="${SUDO_USER:-vboxuser}"
USER_HOME="$(getent passwd "$RUN_USER" | cut -d: -f6)"
[ -n "$USER_HOME" ] || USER_HOME="/home/vboxuser"
WORK="${RUSTWIN_WORK:-$USER_HOME/rust-win-os-build}"
CHROOT="$WORK/chroot"
ISODIR="$WORK/iso"
OUTDIR="$SHARED/distro-builder/output"
ISO_PATH="$OUTDIR/rustos-0.3.0-amd64.iso"
DEBIAN_SUITE="bookworm"
DEBIAN_MIRROR="http://deb.debian.org/debian"

log() { echo "[build-iso $(date +%H:%M:%S)] $*"; }

mkdir -p "$OUTDIR"
if [ "${CLEAN:-0}" = "1" ]; then
  log "CLEAN=1: wiping $WORK"
  umount -R "$CHROOT" 2>/dev/null || true
  rm -rf "$WORK"
fi
mkdir -p "$WORK" "$ISODIR/live" "$ISODIR/boot/grub"

cleanup_mounts() {
  umount -R "$CHROOT/sys" 2>/dev/null || true
  umount -R "$CHROOT/proc" 2>/dev/null || true
  umount -R "$CHROOT/dev" 2>/dev/null || true
}
trap cleanup_mounts EXIT

# ---------------------------------------------------------------- debootstrap
if [ ! -x "$CHROOT/bin/bash" ]; then
  log "debootstrap $DEBIAN_SUITE (minbase) -> $CHROOT"
  rm -rf "$CHROOT"; mkdir -p "$CHROOT"
  debootstrap --arch=amd64 --variant=minbase "$DEBIAN_SUITE" "$CHROOT" "$DEBIAN_MIRROR"
else
  log "chroot exists, skipping debootstrap (CLEAN=1 to redo)"
fi

# apt sources: main + non-free-firmware (bookworm component split)
cat > "$CHROOT/etc/apt/sources.list" <<EOF
deb $DEBIAN_MIRROR $DEBIAN_SUITE main non-free-firmware
deb $DEBIAN_MIRROR $DEBIAN_SUITE-updates main non-free-firmware
deb http://security.debian.org/debian-security $DEBIAN_SUITE-security main non-free-firmware
EOF

mount -t proc proc "$CHROOT/proc"
mount --bind /sys "$CHROOT/sys"
mount --bind /dev "$CHROOT/dev"
cp -L /etc/resolv.conf "$CHROOT/etc/resolv.conf" || echo "nameserver 1.1.1.1" > "$CHROOT/etc/resolv.conf"

# Copy the whole RustOS apps workspace into the chroot. The crates share one
# Cargo.lock and [workspace.dependencies], so they cannot be built standalone.
log "copying RustOS apps workspace into chroot"
rm -rf "$CHROOT/root/rustwin-apps"
mkdir -p "$CHROOT/root/rustwin-apps"
cp "$SHARED/apps/Cargo.toml" "$SHARED/apps/Cargo.lock" "$CHROOT/root/rustwin-apps/"
for member in pulsewin rustos-files rustos-theme rustos-pad rustos-term; do
  mkdir -p "$CHROOT/root/rustwin-apps/$member"
  cp "$SHARED/apps/$member/Cargo.toml" "$CHROOT/root/rustwin-apps/$member/"
  cp -r "$SHARED/apps/$member/src" "$CHROOT/root/rustwin-apps/$member/"
done
mkdir -p "$CHROOT/root/rustwin-apps/assets/icons"
cp "$SHARED/apps/assets/icons/"{crate,etch,forge,pulse}.svg "$CHROOT/root/rustwin-apps/assets/icons/"

# Copy app icons directly into the chroot icon theme (host source survives
# the chroot-side `rm -rf /root/rustwin-apps` purge).
mkdir -p "$CHROOT/usr/share/icons/hicolor/scalable/apps"
cp "$SHARED/apps/assets/icons/"{crate,etch,forge,pulse}.svg "$CHROOT/usr/share/icons/hicolor/scalable/apps/"
chmod 0644 "$CHROOT/usr/share/icons/hicolor/scalable/apps/"{crate,etch,forge,pulse}.svg

# ------------------------------------------------------------ chroot setup
cat > "$CHROOT/root/chroot-setup.sh" <<'CHROOT_EOF'
#!/bin/bash
set -euo pipefail
export DEBIAN_FRONTEND=noninteractive
export PATH="$HOME/.cargo/bin:$PATH"
echo "[chroot] apt update"
apt-get update -y

echo "[chroot] base system (systemd, live-boot, kernel, network-manager)"
apt-get install -y --no-install-recommends \
  systemd systemd-sysv dbus sudo locales keyboard-configuration console-setup \
  live-boot live-config initramfs-tools \
  network-manager ca-certificates curl gnupg \
  xf86-video-qxl qemu-guest-agent spice-vdagent 2>/dev/null || \
apt-get install -y --no-install-recommends \
  systemd systemd-sysv dbus sudo locales keyboard-configuration console-setup \
  live-boot live-config initramfs-tools network-manager ca-certificates curl gnupg
apt-get install -y --no-install-recommends linux-image-amd64

echo "[chroot] KDE Plasma desktop + SDDM"
apt-get install -y --no-install-recommends kde-plasma-desktop kwin-x11 sddm || true
apt-get install -y --no-install-recommends sddm-theme-breeze plasma-nm xbindkeys || true
# X11/XKB input stack: without libxkbcommon-x11 and xkbdata, egui/winit can drop keys.
apt-get install -y --no-install-recommends libxkbcommon0 libxkbcommon-x11-0 x11-xkb-utils xbindkeys locales

echo "[chroot] hostname + locale"
hostname rustos || true
echo "rustos" > /etc/hostname
printf '127.0.0.1 localhost\n127.0.1.1 rustos\n' >> /etc/hosts

echo "[chroot] os-release branding (RustOS 0.3.0)"
sed -i 's/^NAME=.*/NAME="RustOS"/' /etc/os-release
sed -i 's/^VERSION=.*/VERSION="0.3.0 (Milestone 3)"/' /etc/os-release
sed -i 's/^VERSION_ID=.*/VERSION_ID="0.3.0"/' /etc/os-release
sed -i 's/^PRETTY_NAME=.*/PRETTY_NAME="RustOS 0.3.0"/' /etc/os-release
sed -i 's/^VERSION_CODENAME=.*/VERSION_CODENAME="rustos"/' /etc/os-release
grep -E '^(NAME|VERSION|VERSION_ID|PRETTY_NAME)=' /etc/os-release
# Enable en_US.UTF-8 exactly once, then pin the session locale. A non-UTF-8
# locale is a common cause of silently dropped keystrokes in X11 GUI apps.
sed -i 's/^# *en_US.UTF-8 UTF-8/en_US.UTF-8 UTF-8/' /etc/locale.gen || true
grep -q '^en_US.UTF-8 UTF-8' /etc/locale.gen || echo 'en_US.UTF-8 UTF-8' >> /etc/locale.gen
locale-gen en_US.UTF-8 || true
cat > /etc/environment <<'ENV_EOF'
LANG=en_US.UTF-8
LC_ALL=en_US.UTF-8
XMODIFIERS=@im=none
WINIT_UNIX_BACKEND=x11
ENV_EOF
chmod 0644 /etc/environment

echo "[chroot] users (dev live-image credentials: rustwin/rustwin, root/root)"
id rustwin >/dev/null 2>&1 || useradd -m -s /bin/bash rustwin
echo "rustwin:rustwin" | chpasswd
echo "root:root" | chpasswd
usermod -aG sudo,video,audio,plugdev,netdev rustwin || true
mkdir -p /etc/sudoers.d
echo "rustwin ALL=(ALL) NOPASSWD:ALL" > /etc/sudoers.d/rustwin
chmod 0440 /etc/sudoers.d/rustwin

echo "[chroot] SDDM autologin (live session convenience)"
mkdir -p /etc/sddm.conf.d
cat > /etc/sddm.conf.d/autologin.conf <<'SDDM_EOF'
[Autologin]
User=rustwin
Session=plasma.desktop
Relogin=true
SDDM_EOF
# Baked main config as fallback: live-config rewrites /etc/sddm.conf at boot
# from the username= kernel param (grub.cfg passes username=rustwin); keep
# the image copy consistent so SDDM autologin targets a real user either way.
cat > /etc/sddm.conf <<'SDDM_EOF'
[Autologin]
User=rustwin
Session=plasma.desktop
Relogin=true
SDDM_EOF
systemctl enable sddm >/dev/null 2>&1 || true
systemctl enable NetworkManager >/dev/null 2>&1 || true

echo "[chroot] build deps + pulsewin runtime libs (dlopen'd by winit/glutin)"
apt-get install -y --no-install-recommends \
  build-essential pkg-config \
  libxkbcommon-dev libwayland-dev libegl-dev libgl-dev libopengl-dev \
  libx11-dev libxcursor-dev libxi-dev libxrandr-dev libxinerama-dev libxext-dev \
  libdbus-1-dev libudev-dev
apt-get install -y --no-install-recommends \
  libxkbcommon0 libwayland-client0 libwayland-cursor0 libegl1 libgl1 \
  libx11-6 libxcursor1 libxi6 libxrandr2 libxinerama1 libxext6 \
  libdbus-1-3 libudev1 fonts-dejavu-core

echo "[chroot] rustup (minimal) + build RustOS apps against bookworm glibc"
if [ ! -x "$HOME/.cargo/bin/cargo" ]; then
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain stable
fi
export PATH="$HOME/.cargo/bin:$PATH"
cd /root/rustwin-apps
for bin in pulsewin rustos-files rustos-pad rustos-term; do
  echo "[chroot] building $bin ..."
  cargo build --release --locked -p "$bin"
  install -m 0755 "target/release/$bin" /usr/local/bin/"$bin"
  echo "[chroot] $bin built: $(ldd /usr/local/bin/$bin | tr '\n' ' ')"
  file /usr/local/bin/$bin || true
done

echo "[chroot] purge build toolchain/deps, keep runtime libs"
apt-get purge -y build-essential pkg-config curl \
  libxkbcommon-dev libwayland-dev libegl-dev libgl-dev libopengl-dev \
  libx11-dev libxcursor-dev libxi-dev libxrandr-dev libxinerama-dev libxext-dev \
  libdbus-1-dev libudev-dev || true
apt-get autoremove -y || true
rm -rf /root/.cargo /root/.rustup /root/rustwin-apps
apt-get clean

echo "[chroot] Pulse desktop entry + shortcut config (skel)"
mkdir -p /usr/share/applications /etc/skel/Desktop /etc/skel/.config/autostart
cat > /usr/share/applications/org.rustwin.pulsewin.desktop <<'DT_EOF'
[Desktop Entry]
Type=Application
Name=Pulse
GenericName=Task Manager
Comment=Rust Task Manager for Rust Windows OS
Exec=/usr/local/bin/pulsewin
Icon=pulse
Terminal=false
Categories=System;Monitor;
StartupNotify=true
DT_EOF
chmod 0644 /usr/share/applications/org.rustwin.pulsewin.desktop
cp /usr/share/applications/org.rustwin.pulsewin.desktop /etc/skel/Desktop/pulsewin.desktop
chmod +x /etc/skel/Desktop/pulsewin.desktop

# --------------------------------------------------- rustos-files integration
echo "[chroot] Crate desktop entry, mime default, Win+E shortcut, taskbar pin"
cat > /usr/share/applications/rustos-files.desktop <<'DT_EOF'
[Desktop Entry]
Type=Application
Name=Crate
GenericName=File Manager
Comment=Native Rust File Explorer for RustOS
Exec=/usr/local/bin/rustos-files
Icon=crate
Terminal=false
Categories=System;FileManager;
MimeType=inode/directory;
StartupNotify=true
DT_EOF
chmod 0644 /usr/share/applications/rustos-files.desktop
cp /usr/share/applications/rustos-files.desktop /etc/skel/Desktop/rustos-files.desktop
chmod +x /etc/skel/Desktop/rustos-files.desktop 2>/dev/null || true

# Default inode/directory handler (xdg-utils if present, plus manual mimeapps.list)
if command -v xdg-mime >/dev/null 2>&1; then
  xdg-mime default rustos-files.desktop inode/directory || true
fi

# RustOS Pad desktop entry
cat > /usr/share/applications/rustos-pad.desktop <<'DT_EOF'
[Desktop Entry]
Type=Application
Name=Etch
GenericName=Text Editor
Comment=Native Rust Text Editor for RustOS
Exec=/usr/local/bin/rustos-pad
Icon=etch
Terminal=false
Categories=Office;TextEditor;
StartupNotify=true
DT_EOF
chmod 0644 /usr/share/applications/rustos-pad.desktop
cp /usr/share/applications/rustos-pad.desktop /etc/skel/Desktop/rustos-pad.desktop 2>/dev/null || true
chmod +x /etc/skel/Desktop/rustos-pad.desktop 2>/dev/null || true

# RustOS Term desktop entry
cat > /usr/share/applications/rustos-term.desktop <<'DT_EOF'
[Desktop Entry]
Type=Application
Name=Forge
GenericName=Terminal
Comment=Native Rust PTY Terminal Emulator for RustOS
Exec=/usr/local/bin/rustos-term
Icon=forge
Terminal=false
Categories=System;TerminalEmulator;
StartupNotify=true
DT_EOF
chmod 0644 /usr/share/applications/rustos-term.desktop
cp /usr/share/applications/rustos-term.desktop /etc/skel/Desktop/rustos-term.desktop 2>/dev/null || true
chmod +x /etc/skel/Desktop/rustos-term.desktop 2>/dev/null || true

mkdir -p /etc/skel/.config
cat > /etc/skel/.config/mimeapps.list <<'MIME_EOF'
[Default Applications]
inode/directory=rustos-files.desktop
text/plain=rustos-pad.desktop
x-terminal-emulator=rustos-term.desktop
MIME_EOF
chmod 0644 /etc/skel/.config/mimeapps.list

# Install app icons into the hicolor theme (copied directly from host above).
mkdir -p /usr/share/icons/hicolor/scalable/apps
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -f -t /usr/share/icons/hicolor || true
fi

# Meta+E (Win+E) -> rustos-files.
# Layer 1: KDE khotkeys custom shortcut.
cat > /etc/skel/.config/khotkeysrc <<'KHOTKEYS_EOF'
[Shortcuts]
_rustos-files=Meta+E,Meta+E,Launch RustOS Files
_rustos-pad=Meta+P,Meta+P,Launch RustOS Pad
_rustos-term=Meta+T,Meta+T,Launch RustOS Term

[_launch]
_rustos-files_Command=/usr/local/bin/rustos-files
_rustos-pad_Command=/usr/local/bin/rustos-pad
_rustos-term_Command=/usr/local/bin/rustos-term

[Data]
_rustos-files_Comment=Launch Crate
_rustos-files_Enabled=true
_rustos-files_Name=Launch Crate
_rustos-files_Command=/usr/local/bin/rustos-files
_rustos-files_CommandType=Command
_rustos-files_Icon=crate
_rustos-pad_Comment=Launch Etch
_rustos-pad_Enabled=true
_rustos-pad_Name=Launch Etch
_rustos-pad_Command=/usr/local/bin/rustos-pad
_rustos-pad_CommandType=Command
_rustos-pad_Icon=etch
_rustos-term_Comment=Launch Forge
_rustos-term_Enabled=true
_rustos-term_Name=Launch Forge
_rustos-term_Command=/usr/local/bin/rustos-term
_rustos-term_CommandType=Command
_rustos-term_Icon=forge
KHOTKEYS_EOF

# Layer 2 is generated once, below, as a complete file (no duplicate bindings).

# Bottom taskbar pin next to the Start button (KDE panel launcher list, best effort).
cat > /etc/skel/.config/plasma-desktop-appletsrc <<'PLASMA_EOF'
[Containments][1][Applets][24]
immutability=1
plugin=org.kde.plasma.taskmanager

[Containments][1][Applets][24][Configuration]
Launchers=org.kde.plasma.kickoff.desktop,/usr/share/applications/rustos-files.desktop,/usr/share/applications/rustos-pad.desktop,/usr/share/applications/rustos-term.desktop,org.kde.plasma.krunner
PLASMA_EOF

chmod 0644 /etc/skel/.config/khotkeysrc /etc/skel/.xbindkeysrc /etc/skel/.config/plasma-desktop-appletsrc

# Dark theme (Breeze Dark) + double-click (Windows-style) in KDE defaults
cat > /etc/skel/.config/kdeglobals <<'KDE_EOF'
[General]
ColorScheme=BreezeDark
[Icons]
Theme=breeze-dark
[KDE]
SingleClick=false
KDE_EOF

# Ctrl+Shift+Esc -> launch Pulse, Ctrl+Alt+T -> Forge, Win+E -> Crate.
# Generate the complete xbindkeysrc once: repeated `cat >>` appends duplicate
# bindings, which let KDE/xbindkeys race and launch the wrong app.
mkdir -p /etc/skel/.config
cat > /etc/skel/.config/kglobalshortcutsrc <<'KS_EOF'
[org.kde.dolphin.desktop]
_k_friendly_name=Dolphin
_launch=

[ksmserver]
KS_EOF
cat > /etc/skel/.xbindkeysrc <<'XB_EOF'
"rustos-files"
  mod4+e
"rustos-term"
  control+mod1+t
"pulsewin"
  control+shift+Escape
XB_EOF
cat > /etc/skel/.config/autostart/xbindkeys.desktop <<'XB_EOF'
[Desktop Entry]
Type=Application
Name=XBindKeys (Ctrl+Shift+Esc -> Pulse)
Exec=xbindkeys
Terminal=false
X-GNOME-Autostart-enabled=true
XB_EOF
chmod 0644 /etc/skel/.config/autostart/xbindkeys.desktop /etc/skel/.xbindkeysrc /etc/skel/.config/kglobalshortcutsrc

# PulseWin is manual-launch only: never place it in autostart, in the skel
# image or in any home directory copied from it.
rm -f /etc/skel/.config/autostart/pulsewin.desktop
rm -f /etc/xdg/autostart/pulsewin.desktop

# The rustwin account was created BEFORE the skel overlay above was written,
# so copy the overlay into its home explicitly (fixes autostart/shortcuts).
mkdir -p /home/rustwin/.config/autostart /home/rustwin/Desktop
cp -a /etc/skel/.config/. /home/rustwin/.config/
cp -a /etc/skel/Desktop/. /home/rustwin/Desktop/ 2>/dev/null || true
cp -a /etc/skel/.xbindkeysrc /home/rustwin/.xbindkeysrc
rm -f /home/rustwin/.config/autostart/pulsewin.desktop
chmod +x /home/rustwin/Desktop/pulsewin.desktop 2>/dev/null || true
chmod +x /home/rustwin/Desktop/rustos-files.desktop 2>/dev/null || true
chmod +x /home/rustwin/Desktop/rustos-pad.desktop 2>/dev/null || true
chmod +x /home/rustwin/Desktop/rustos-term.desktop 2>/dev/null || true
chown -R rustwin:rustwin /home/rustwin/.config /home/rustwin/Desktop /home/rustwin/.xbindkeysrc
echo "[chroot] rustwin home overlay: $(ls /home/rustwin/.config/autostart/ | tr '\n' ' ')"

echo "[chroot] initramfs with live-boot hooks"
cd /
update-initramfs -u -k all || true
ls -la /boot/

echo "[chroot] cleanup for squashfs"
apt-get clean || true
rm -rf /var/lib/apt/lists/* /var/cache/apt/archives/*.deb /var/log/* /var/tmp/* /tmp/*
history -c || true
rm -f /root/.bash_history /home/rustwin/.bash_history
truncate -s 0 /etc/machine-id || true
echo "[chroot] SETUP_DONE"
CHROOT_EOF
chmod +x "$CHROOT/root/chroot-setup.sh"

log "running chroot setup (KDE install + Pulse + Crate build; this takes a while)"
chroot "$CHROOT" /bin/bash /root/chroot-setup.sh 2>&1 | tee "$WORK/chroot-setup.log"
rm -f "$CHROOT/root/chroot-setup.sh"
cleanup_mounts
trap - EXIT

# ------------------------------------------------------------------- ISO tree
log "assembling ISO tree"
KERNEL=$(ls -1 "$CHROOT/boot/vmlinuz-"* | sort -V | tail -1)
INITRD=$(ls -1 "$CHROOT/boot/initrd.img-"* | sort -V | tail -1)
[ -n "$KERNEL" ] && [ -n "$INITRD" ] || { echo "kernel/initrd not found in chroot/boot" >&2; ls -la "$CHROOT/boot"; exit 1; }
cp "$KERNEL" "$ISODIR/live/vmlinuz"
cp "$INITRD" "$ISODIR/live/initrd.img"

cat > "$ISODIR/boot/grub/grub.cfg" <<'GRUB_EOF'
set timeout=5
set default=0
insmod all_video
insmod gzio
insmod part_gpt
insmod part_msdos
insmod fat
insmod ext2
menuentry "RustOS Live" {
    linux /live/vmlinuz boot=live username=rustwin quiet splash
    initrd /live/initrd.img
}
menuentry "RustOS Live (debug console shell)" {
    linux /live/vmlinuz boot=live username=rustwin quiet splash systemd.unit=rescue.target
    initrd /live/initrd.img
}
GRUB_EOF

log "mksquashfs (zstd) -> live/filesystem.squashfs"
mksquashfs "$CHROOT" "$ISODIR/live/filesystem.squashfs" \
  -comp zstd -Xcompression-level 3 -b 1M -noappend -quiet \
  -e "$WORK/chroot-setup.log" 2>&1 | tee "$WORK/mksquashfs.log" || true
# note: -e excludes only the log if inside chroot path; squashfs must exist:
[ -s "$ISODIR/live/filesystem.squashfs" ] || { echo "squashfs failed" >&2; exit 1; }

log "grub-mkrescue -> $ISO_PATH"
grub-mkrescue -o "$ISO_PATH" "$ISODIR" --compress=xz 2>&1 | tee "$WORK/grub-mkrescue.log"

log "result:"
ls -lh "$ISO_PATH"
sha256sum "$ISO_PATH" | tee "$OUTDIR/rustos-0.3.0-amd64.iso.sha256"
echo "[build-iso] verify binaries inside squashfs:"
unsquashfs -l "$ISODIR/live/filesystem.squashfs" 2>/dev/null | grep -E 'usr/local/bin/(pulsewin|rustos-files|rustos-pad|rustos-term)|usr/share/icons/hicolor/scalable/apps/(crate|etch|forge|pulse)\.svg' || true
echo "[build-iso] BUILD_ISO_DONE"
