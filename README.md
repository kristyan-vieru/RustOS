# RustOS

A lightweight Debian Bookworm live ISO featuring a custom suite of desktop apps written in Rust (`eframe`/`egui`).

> **Status:** Early live preview (`v0.3.0`). This is **not** a fully operational or daily-driver OS yet — there is no disk installer, and it is meant to be booted in a VM (QEMU or VirtualBox).

## Apps

All apps live in a single Cargo workspace and share a common dark-and-orange theme (`rustos-theme`) with custom SVG icons bundled into the system's icon theme.

| App | Crate | What it does |
| --- | --- | --- |
| **Pulse** | `pulsewin` | System monitor and telemetry dashboard (CPU, memory, process list) |
| **Crate** | `rustos-files` | File manager |
| **Etch** | `rustos-pad` | Text editor with tabs, line numbers, wrap toggle, and status bar |
| **Forge** | `rustos-term` | Terminal emulator running bash with tabbed sessions and a block cursor |

The current ISO runs on KDE Plasma while the core apps are being built out; the plan is to swap KDE for a lighter window manager later on.

## Try It (VM)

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

- Replace KDE Plasma with a lighter window manager
- Add more core desktop apps in Rust
- Add a disk installer once the base environment is further along

## Development Log

Progress is being documented as short videos alongside releases — check the [Releases](https://github.com/kristyan-vieru/RustOS/releases) page for published builds.
