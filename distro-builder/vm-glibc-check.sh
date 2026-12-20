#!/bin/bash
BIN=/mnt/rust-win-os/distro-builder/output/pulsewin-linux-ubuntu
echo "=== max GLIBC symbols (Ubuntu-built pulsewin) ==="
objdump -T "$BIN" 2>/dev/null | grep -o 'GLIBC_[0-9.]*' | sort -uV | tail -5
echo "=== bookworm glibc is 2.36; >=2.37 symbols would break on bookworm ==="
echo "=== file ==="; file "$BIN"
