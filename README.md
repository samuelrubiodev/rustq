# RustQ

**RustQ** is a modern, GPU-accelerated desktop manager for **QEMU** virtual machines, built with **Rust** and **GPUI** (`gpui 0.3.0` + `gpui_platform 0.3.0`).

> [!WARNING]
> **Early-Development Notice:** RustQ is actively evolving and interacts directly with host hypervisors (WHPX, KVM, HVF), firmware (UEFI/OVMF), and different QEMU versions. Depending on your CPU, OS, or guest ISO, you may encounter compatibility quirks or bugs.
>
> If something fails to boot or behaves unexpectedly, please [**open an issue on GitHub**](https://github.com/samuelrubiodev/rustq/issues) attaching the output from the built-in **Logs** tab (**Copy logs** / **Export .log**), or feel free to [**contribute a pull request**](CONTRIBUTING.md) to help fix it.

## Features

- **Modern GPUI Desktop Interface**: Custom frameless titlebar, industrial dark/light/auto themes, unified SVG iconography, native OS file/folder pickers, dashboard status filters (`All` / `Running` / `Stopped`), and keyboard shortcuts (`Ctrl+N`, `Ctrl+,`, `Ctrl+1`–`3`).
- **Fast VM Creation & Quick Profiles**: Guided creation flow with built-in profiles (**Linux Desktop**, **Linux Server**, **Windows**, **Light Lab**), adaptive host CPU/RAM presets, real `qemu-img` virtual disk provisioning (`qcow2` / `raw`), and live `qemu-system-*` command preview.
- **Full Lifecycle & QMP Control**: Start, graceful **ACPI Shutdown**, **Reset**, **Pause / Resume**, and **Force Stop** via a pure-Rust QMP client, with live background process monitoring.
- **UEFI (OVMF/EDK2) & BIOS Firmware**: Automatic discovery of QEMU/system OVMF firmware, per-VM NVRAM handling (including combined `-bios ovmf-whpx.fd` on Windows WHPX), and configurable boot order (`Disk -> ISO`, `ISO -> Disk`, `Boot Menu`).
- **Storage, Snapshots & Cloning**: Inspect real disk usage via `qemu-img info`, expand virtual disks, attach secondary data disks, manage internal `qcow2` snapshots (create, restore, delete), and clone existing VMs.
- **Networking & Port Forwarding**: User-mode NAT with an interactive host-to-guest **port forwarding (`hostfwd`)** table, selectable NIC models (`virtio-net-pci`, `e1000`, `rtl8139`), and an **Isolated** no-network mode.
- **Host CPU Compatibility & Visual QEMU Tuning**: Detects the host processor (including Intel 12th–14th Gen / Core Ultra hybrid P+E CPUs and AMD Ryzen) to apply safe WHPX defaults automatically, plus a visual **Advanced** studio to adjust `-cpu` presets, WHPX `kernel-irqchip`, Hyper-V enlightenments, 1-click diagnostic fixes, and removable custom flag chips.
- **Live Diagnostic Console**: Captures live QEMU `stdout` / `stderr` and RustQ runtime events in a dedicated **Logs** tab with one-click copy, `.log` export, and clear.
- **4-Tier QEMU Detection & Portable Mode**: Automatically locates QEMU via (1) manual path, (2) portable `data/runtime/qemu`, (3) well-known OS locations, and (4) `PATH`, or imports a local portable QEMU ZIP. Placing `portable.flag` next to `RustQ.exe` keeps settings, machines, and runtime self-contained.
- **Bilingual UI**: Live **Spanish (`es`)** and **English (`en`)** localization loaded from `resources/locales/`.

## Architecture

RustQ is organized as a Cargo Workspace with unidirectional dependencies and `#![forbid(unsafe_code)]`:

```text
rustq/
├── apps/
│   └── rustq-desktop/      # Composition root, logging, dependency injection
├── crates/
│   ├── rustq-core/         # Pure domain models, settings, validation, service traits
│   ├── rustq-platform/     # OS paths, portable.flag, host CPU/RAM/accel probing, TOML persistence
│   ├── rustq-qemu/         # 4-tier QEMU detector, OVMF locator, QMP client, qemu-img & VM runner
│   ├── rustq-runtime/      # Pinned version manifest, SHA-256 verifier, safe ZIP extractor
│   └── rustq-ui/           # GPUI views, design system, themes, SVG icons, i18n
├── resources/
│   ├── icons/              # Unified SVG icon family
│   └── locales/            # es.toml and en.toml translations
├── docs/
│   ├── architecture.md     # Architectural decisions & dependency rules
│   ├── development.md      # Build, run, and test instructions (Windows 11 & Linux)
│   ├── ROADMAP.md          # Project roadmap and release milestones
│   ├── FUTURE_VISION.md    # Long-term UX vision (Guided Mode, auto-healing, Power User mode)
│   └── RUNTIME_PACKAGING.md # Portable QEMU runtime packaging guide
└── .github/workflows/
    ├── ci.yml              # Format, clippy, test, release build & Windows portable artifact
    └── release.yml         # Tagged GitHub Releases with portable ZIP + SHA-256
```

## Quick Start

```bash
# Check formatting, lints, and unit tests
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked

# Run the desktop application
cargo run -p rustq-desktop
```

Prebuilt Windows x64 portable builds are available on the [Releases](https://github.com/samuelrubiodev/rustq/releases) page.

## Documentation & Contributing

- [Development, Build & Test Guide](docs/development.md)
- [Architecture & Design Decisions](docs/architecture.md)
- [Roadmap](docs/ROADMAP.md) & [Future UX Vision](docs/FUTURE_VISION.md)
- [Contributing Guide](CONTRIBUTING.md) — issues, bug reports, and pull requests are welcome.
