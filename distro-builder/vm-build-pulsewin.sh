#!/bin/bash
set -x
export PATH="$HOME/.cargo/bin:$PATH"
export CARGO_TARGET_DIR="$HOME/pulsewin-target"
cd /mnt/rust-win-os/apps/pulsewin || exit 1
cargo build --release --target x86_64-unknown-linux-gnu
echo "CARGO_EXIT:$?"
ls -la "$CARGO_TARGET_DIR/x86_64-unknown-linux-gnu/release/pulsewin" 2>&1
file "$CARGO_TARGET_DIR/x86_64-unknown-linux-gnu/release/pulsewin" 2>&1
ldd "$CARGO_TARGET_DIR/x86_64-unknown-linux-gnu/release/pulsewin" 2>&1 | head -30
# copy ELF binary back to shared folder next to the Windows .exe (distinct name, no .exe)
cp -f "$CARGO_TARGET_DIR/x86_64-unknown-linux-gnu/release/pulsewin" /mnt/rust-win-os/apps/pulsewin/target/release/pulsewin-linux
cp -f "$CARGO_TARGET_DIR/x86_64-unknown-linux-gnu/release/pulsewin" /mnt/rust-win-os/distro-builder/output/pulsewin-linux-ubuntu 2>/dev/null
mkdir -p /mnt/rust-win-os/distro-builder/output
cp -f "$CARGO_TARGET_DIR/x86_64-unknown-linux-gnu/release/pulsewin" /mnt/rust-win-os/distro-builder/output/pulsewin-linux-ubuntu
echo BUILD_DONE
