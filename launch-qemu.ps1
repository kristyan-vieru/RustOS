$QEMU = "C:\Program Files\qemu\qemu-system-x86_64.exe"
$ISO = "C:\Projects\rust-win-os\distro-builder\output\rustos-0.3.0-amd64.iso"
& $QEMU -accel tcg,thread=multi -m 2G -smp 2 -drive "file=$ISO,media=cdrom,readonly=on" -boot d -vga std -display sdl -monitor "tcp:127.0.0.1:4446,server,nowait" -serial "file:C:\Projects\rust-win-os\docs-videos\captures-episode3\serial-launch.log" -device virtio-keyboard-pci -device virtio-mouse-pci -netdev user,id=net0 -device virtio-net-pci,netdev=net0
