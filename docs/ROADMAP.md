# RustQ — Roadmap

This document summarizes **RustQ**'s completed milestones and the planned work leading up to `v1.0.0`.

## Completed Releases

### `v0.1.0` — Architectural Foundation, VM Lifecycle & Portable Runtime
- Modular 6-crate Cargo workspace (`rustq-core`, `rustq-platform`, `rustq-qemu`, `rustq-runtime`, `rustq-ui`, `rustq-desktop`) built with `gpui 0.3.0` + `gpui_platform 0.3.0` and `#![forbid(unsafe_code)]`.
- 4-tier QEMU detection, virtual disk creation via `qemu-img`, persistent `vm.toml` catalog, inline VM editing, portable QEMU ZIP import with SHA-256 verification, Light/Dark/Auto themes, `es`/`en` localization, and GitHub Actions CI/Release workflows.

### `v0.2.0` — Visual Redesign, QMP Control, Snapshots & Disk Management
- Complete UI redesign with an industrial visual identity (carbon black + Rust orange) and adaptive host CPU/RAM presets.
- Pure-Rust TCP **QMP** client for graceful ACPI shutdown, reset, pause/resume, and live status queries.
- Real disk inspection via `qemu-img info`, virtual disk resizing, secondary data disks, full internal `qcow2` snapshot management, and VM cloning.
- Improved QEMU input and display defaults (`qemu-xhci`, `usb-tablet`, `usb-kbd`, `virtio-vga` with EDID, and `zoom-to-fit=on`).

### `v0.3.0` — UEFI Firmware, NAT Networking, Live Diagnostics & CPU Compatibility
- **BIOS / UEFI (OVMF/EDK2)** firmware selector with automatic discovery, per-VM NVRAM handling, and unified firmware (`ovmf-whpx.fd`) under Windows WHPX.
- Configurable boot order (`Disk -> ISO`, `ISO -> Disk`, `Boot Menu`) and 4 quick VM creation profiles (**Linux Desktop**, **Linux Server**, **Windows**, **Light Lab**).
- User-mode NAT networking with a visual **port forwarding (`hostfwd`)** table, selectable NIC models (`virtio-net-pci`, `e1000`, `rtl8139`), and an **Isolated** no-network mode (`-nic none`).
- Live **Logs** console (500-line circular buffer with copy, `.log` export, and clear), Dashboard status filters, and global keyboard shortcuts.
- Automatic host CPU detection (including Intel 12th–14th Gen / Core Ultra hybrid P+E CPUs and AMD Ryzen) with safe WHPX defaults (`Westmere` and in-kernel `irqchip` optimized for Windows 11 / QEMU 11+), plus a visual **Advanced QEMU Parameters** studio.

## Upcoming Milestones

### Security & Seamless Auxiliary Tooling (In Progress on `dev`)
- **UEFI Secure Boot & TPM 2.0 (`swtpm`)**: per-VM Secure Boot OVMF/SMM support and `swtpm` process management (`tpm-crb` / `tpm-tis` / `tpm-tis-device`).
- **Zero-friction Windows `swtpm` delivery**: build/bundle `swtpm.exe` via CI in the Windows portable package or support verified on-demand download from within RustQ (while keeping QEMU downloaded externally).

### Compatibility Engine (`rustq-compat`), Simple / Advanced Modes & Proactive Recovery
See the detailed design in [docs/FUTURE_VISION.md](FUTURE_VISION.md):
- **Simple Mode by default** without technical jargon, paired with an optional **Advanced Mode** for granular QEMU parameter control.
- **Dedicated `rustq-compat` engine**: analyzes host hardware, OS/hypervisor state, and live probed QEMU capabilities (`-machine help`, `-cpu help`, `-device help`)—never conflating KVM rules with WHPX.
- **Three-level error handling**: pre-flight prevention checks, evidence-based diagnostics (distinguishing confirmed vs. possible causes), and safe single-variable automatic recovery.
- **Compatibility Knowledge Base**: structured, UI-independent issue/workaround catalog with explicit confidence tiers (*Confirmed via testing*, *Reproduced by users*, *Hypothesis pending validation*).

### Cross-Platform Support, Official Runtime & `v1.0.0`
- **Full Linux support**: `/dev/kvm` and permission checks, standard XDG paths, and automated packaging (`.tar.gz` / AppImage + `.sha256`).
- **Full macOS support**: Hypervisor.framework (`hvf`) detection, native Apple Silicon (`aarch64`) / Intel (`x86_64`) support, and `.dmg` / `.tar.gz` packaging.
- **Official portable QEMU runtime**: SHA-256 verified portable runtime artifacts for one-click download and installation.
- **`v1.0.0` stabilization**: end-to-end testing, accessibility and performance audits, and complete user documentation.
