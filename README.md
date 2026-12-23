[rustos_readme (1).md](https://github.com/user-attachments/files/36769383/rustos_readme.1.md)
# RustOS

A dual-track operating system project written in Rust: a lightweight **Debian Bookworm live ISO** (`v0.3.0`) with custom `eframe`/`egui` desktop apps, and a **bare-metal `x86_64` UEFI kernel** (`no_std`, `x86_64-unknown-none`).

> **Status:** Early preview. Neither track is a fully operational or daily-driver OS yet — both are meant to be booted and tested in a VM (QEMU or VirtualBox).

## Bare-Metal Kernel (`kernel/`)

A custom UEFI-booted `x86_64` kernel built with zero `std` and zero `core::fmt`, rendering to a `1280x800` linear framebuffer (`#111418` dark theme with orange accents and `noto-sans-mono-bitmap` anti-aliased typography).

| Module | What it does |
| --- | --- |
| **`paging.rs`** | Own 4-level x86_64 page tables (`PML4 → PDPT → PD → PT`), identity-mapping the first 1 GiB (kernel, heap, stacks) and UEFI framebuffer (`CR3=0x300000`). |
| **`memory.rs` & `allocator.rs`** | Physical frame allocator (~459 MiB usable RAM in QEMU) and 1 MiB kernel heap at `0x200000`. |
| **`task.rs` & `idt.rs`** | Naked `sysv64` context switcher (`16 KiB` 16-byte-aligned task stacks), cooperative round-robin scheduler, and PIT-driven (`IRQ 0`) preemptive multitasking with a 5-tick time slice. |
| **`ramfs.rs`** | In-memory virtual filesystem (`Vec<u8>` names and contents) seeded with `readme.txt` on boot. |
| **`pci.rs`** | PCI configuration space enumeration over I/O ports `0xCF8`/`0xCFC` with class decoding. |
| **`gui.rs`** | Minimal framebuffer desktop compositor with a top bar, `System Info` and `Files` windows, and a centered dock (`ESC`/`q` returns to the shell). |
| **`shell.rs`** | Interactive shell with clean Backspace/line redraw and built-in commands (`help`, `clear`, `about`, `echo`, `mem`, `ticks`, `heaptest`, `paging`, `ls`, `touch`, `write`, `cat`, `rm`, `ps`, `spawn`, `preempt [on\|off]`, `lspci`, `gui`). |

## Apps (`apps/`)

All apps live in a single Cargo workspace and share a common dark-and-orange theme (`rustos-theme`) with custom SVG icons bundled into the system's icon theme.

| App | Crate | What it does |
| --- | --- | --- |
| **Pulse** | `pulsewin` | System monitor and telemetry dashboard (CPU, memory, process list) |
| **Crate** | `rustos-files` | File manager |
| **Etch** | `rustos-pad` | Text editor with tabs, line numbers, wrap toggle, and status bar |
| **Forge** | `rustos-term` | Terminal emulator running bash with tabbed sessions and a block cursor |

The current ISO runs on KDE Plasma while the core apps are being built out; the plan is to swap KDE for a lighter window manager later on.

## Try It (VM)

### Bare-Metal Kernel

```powershell
cd kernel
.\build-and-run.ps1
```

Or launch QEMU directly once `build/esp/` is populated:

```powershell
qemu-system-x86_64 `
  -machine q35 -m 512M `
  -drive if=pflash,format=raw,readonly=on,file="C:\Program Files\qemu\share\edk2-x86_64-code.fd" `
  -drive format=raw,file=fat:rw:build/esp `
  -serial stdio -net none
```

### Live ISO (`v0.3.0`)

1. Download `rustos-0.3.0-amd64.iso` (and optionally `rustos-0.3.0-amd64.iso.sha256`) from [Releases](https://github.com/kristyan-vieru/RustOS/releases).
2. Boot it in **VirtualBox** (4 GB RAM recommended) or **QEMU**:

```bash
qemu-system-x86_64 \
  -m 4096 -smp 4 \
  -cdrom rustos-0.3.0-amd64.iso \
  -boot d -vga std \
  -usb -device usb-tablet \
  -nic user,model=virtio-net-pci
```

On Linux you can add `-enable-kvm -cpu host` for much faster boot and UI rendering.

To verify the download:

```bash
sha256sum -c rustos-0.3.0-amd64.iso.sha256
```

Default live user/host: `rustwin@rustos`.

## Project Structure

```text
kernel/
├── bootloader/        # UEFI bootloader (BOOTX64.EFI)
└── kernel/src/
    ├── main.rs        # Kernel entry & initialization sequence
    ├── gdt.rs         # Global Descriptor Table
    ├── idt.rs         # Interrupt Descriptor Table & PIT IRQ 0
    ├── pic.rs         # Programmable Interrupt Controller
    ├── memory.rs      # Physical frame allocator
    ├── allocator.rs   # Kernel heap allocator
    ├── paging.rs      # 4-level x86_64 page tables (CR3)
    ├── task.rs        # Cooperative & preemptive multitasking
    ├── ramfs.rs       # In-memory virtual filesystem
    ├── pci.rs         # PCI bus enumeration (lspci)
    ├── gui.rs         # Minimal framebuffer desktop compositor
    └── shell.rs       # Interactive shell
apps/
├── Cargo.toml
├── Cargo.lock
├── assets/icons/      # crate.svg, etch.svg, forge.svg, pulse.svg
├── pulsewin/          # Pulse (system monitor)
├── rustos-files/      # Crate (file manager)
├── rustos-pad/        # Etch (text editor)
├── rustos-term/       # Forge (terminal emulator)
└── rustos-theme/      # Shared UI theme
distro-builder/
└── build-iso.sh       # Builds the Debian live ISO and bundles apps + icons
```

## Building from Source

### Build the apps

The workspace crates share one `Cargo.toml` and `Cargo.lock` and are compiled as a lean release build (`lto = "thin"`, `strip = "symbols"`, `codegen-units = 1`):

```bash
cd apps
cargo build --release --workspace
```

### Build the live ISO

`distro-builder/build-iso.sh` is meant to be run inside a Debian/Linux builder environment (such as a Debian VM with the repo mounted):

```bash
bash -n distro-builder/build-iso.sh && bash distro-builder/build-iso.sh
```

The resulting ISO is written to `distro-builder/output/rustos-0.3.0-amd64.iso`.

## Roadmap

- Add VirtIO or AHCI/ATA disk driver for persistent storage beyond `ramfs`
- Expand `gui.rs` with interactive mouse/window focus and live app views
- Add user-mode (Ring 3) isolation and syscall interface
- Replace KDE Plasma with a lighter window manager
- Add more core desktop apps in Rust
- Add a disk installer once the base environment is further along

## Development Log

Progress is being documented as short videos alongside releases — check the [Releases](https://github.com/kristyan-vieru/RustOS/releases) page for published builds.
