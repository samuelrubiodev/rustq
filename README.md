# RustQ

**RustQ** is a modern, GPU-accelerated desktop manager for **QEMU** virtual machines, built with **Rust** and **GPUI** (`gpui 0.3.0` + `gpui_platform 0.3.0`).

> [!WARNING]
> **Early-Development Notice:** RustQ is actively evolving and interacts directly with host hypervisors (WHPX, KVM, HVF), firmware (UEFI/OVMF), and different QEMU versions. Depending on your CPU, OS, or guest ISO, you may encounter compatibility quirks or bugs.
>
> If something fails to boot or behaves unexpectedly, please [**open an issue on GitHub**](https://github.com/samuelrubiodev/rustq/issues) attaching the output from the built-in **Logs** tab (**Copy logs** / **Export .log**), or feel free to [**contribute a pull request**](CONTRIBUTING.md) to help fix it.

## Features

- **Modern GPUI Desktop Interface (Simple & Advanced Modes)**: Custom frameless titlebar, industrial dark/light/auto themes, redesigned **Simple** and **Advanced** modes, unified SVG iconography, native OS file/folder pickers, dashboard status filters (`All` / `Running` / `Stopped`), and keyboard shortcuts (`Ctrl+N`, `Ctrl+,`, `Ctrl+1`–`3`).
- **Integrated Live VNC/RFB Display & Pop-Out Window (`rustq-display`)**: Pure-Rust RFB 3.8 display client embedded directly in the desktop UI with an independent native **pop-out window** option, automatic 1:1 dynamic guest resolution (`ExtendedDesktopSize` `-308`), and physical XT keyboard capture (`QEMU Extended Key Event` `-258` on Windows and Linux Wayland/X11).
- **Pure Compatibility Engine (`rustq-compat`)**: Probes live host hardware (`HostFacts`), QEMU binary capabilities (`QemuFacts` with fingerprint caching), and guest ISOs (`IsoFacts` via a pure-Rust ISO-9660/Joliet + UDF + GPT/MBR El Torito inspector) to resolve a unified `LaunchPlan` across 6 axes, backed by evidence-based diagnostics, safe single-variable recovery, and a 3-layer declarative Knowledge Base (`embedded < remote < local`).
- **Windows 11 Assist ISO Generator**: Automatically detects when a Windows 11 guest lacks host/QEMU TPM (`CONFIG_TPM=n`) or SMM Secure Boot support and generates a deterministic, pure-Rust `autounattend.xml` assist ISO with zero external tools.
- **Fast VM Creation & Quick Profiles**: Guided creation flow with built-in profiles (**Linux Desktop**, **Linux Server**, **Windows**, **Light Lab**), adaptive host CPU/RAM presets, real `qemu-img` virtual disk provisioning (`qcow2` / `raw`), and live `qemu-system-*` command preview emitted from the same `LaunchPlan` used at launch.
- **Full Lifecycle & QMP Control**: Start, graceful **ACPI Shutdown**, **Reset**, **Pause / Resume**, and **Force Stop** via a pure-Rust QMP client, with live background process monitoring.
- **UEFI (OVMF/EDK2) & BIOS Firmware**: Automatic discovery of QEMU JSON firmware descriptors (`share/firmware/*.json`) and system OVMF images, per-VM NVRAM handling (including combined `-bios ovmf-whpx.fd` on Windows WHPX), and configurable boot order (`Disk -> ISO`, `ISO -> Disk`, `Boot Menu`).
- **Storage, Snapshots & Cloning**: Inspect real disk usage via `qemu-img info`, expand virtual disks, attach secondary data disks, manage internal `qcow2` snapshots (create, restore, delete), and clone existing VMs.
- **Networking & Port Forwarding**: User-mode NAT with an interactive host-to-guest **port forwarding (`hostfwd`)** table, selectable NIC models (`virtio-net-pci`, `e1000`, `rtl8139`), and an **Isolated** no-network mode.
- **Live Diagnostic Console**: Captures live QEMU `stdout` / `stderr` and RustQ runtime events in a dedicated **Logs** tab with one-click copy, `.log` export, and clear.
- **4-Tier QEMU Detection & Portable Mode**: Automatically locates QEMU via (1) manual path, (2) portable `data/runtime/qemu`, (3) well-known OS locations, and (4) `PATH`, or imports a local portable QEMU ZIP. Placing `portable.flag` next to `RustQ.exe` keeps settings, machines, and runtime self-contained.
- **Bilingual UI**: Live **Spanish (`es`)** and **English (`en`)** localization loaded from `resources/locales/`.

## Architecture

RustQ is organized as an 8-crate Cargo Workspace with unidirectional dependencies. Every crate except `rustq-platform` enforces `#![forbid(unsafe_code)]`; `rustq-platform` inherits `unsafe_code = "deny"` and allows narrowly scoped, `// SAFETY:`-documented `#[allow(unsafe_code)]` only where OS FFI genuinely requires it (such as `raw_keyboard.rs`):

```text
rustq/
├── apps/
│   └── rustq-desktop/      # Composition root, 3-layer KB loader, logging, DI
├── crates/
│   ├── rustq-core/         # Pure domain models, settings, validation, service traits
│   ├── rustq-compat/       # 100% pure compatibility solver, diagnostics, recovery & default-kb.toml
│   ├── rustq-display/      # Pure-Rust RFB/VNC 3.8 live display client, ExtendedDesktopSize & XT keys
│   ├── rustq-platform/     # OS paths, portable.flag, HostFacts probing, TOML persistence, keyboard helpers
│   ├── rustq-qemu/         # QEMU detector/prober, ISO inspector, Win11 assist ISO, QMP & VM runner
│   ├── rustq-runtime/      # Pinned runtime manifest, SHA-256 verifier, remote compat-kb sync
│   └── rustq-ui/           # GPUI views, embedded/pop-out display, design system, themes, SVG icons, i18n
├── resources/
│   ├── icons/              # Unified SVG icon family
│   └── locales/            # es.toml and en.toml translations
├── docs/
│   ├── architecture.md          # Architectural decisions & dependency rules
│   ├── COMPATIBILITY_ENGINE.md  # rustq-compat architecture & KB rule authoring guide
│   ├── development.md           # Build, run, compat_probe & test instructions
│   ├── ROADMAP.md               # Project roadmap and release milestones
│   ├── FUTURE_VISION.md         # Long-term UX vision (Simple/Advanced mode, auto-healing)
│   └── RUNTIME_PACKAGING.md     # Portable QEMU runtime packaging guide
└── .github/workflows/
    ├── ci.yml              # Format, clippy, test, release build & Windows portable artifact
    ├── compat-kb.yml       # Validated rolling compat-kb GitHub Release publisher
    ├── release.yml         # Tagged GitHub Releases with portable ZIP + SHA-256
    └── runtime-qemu.yml    # Portable QEMU runtime packaging & release workflow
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

- [Compatibility Engine & KB Rule Authoring Guide](docs/COMPATIBILITY_ENGINE.md)
- [Development, Build & Test Guide](docs/development.md)
- [Architecture & Design Decisions](docs/architecture.md)
- [Roadmap](docs/ROADMAP.md) & [Future UX Vision](docs/FUTURE_VISION.md)
- [Contributing Guide](CONTRIBUTING.md) — issues, bug reports, KB rules, and pull requests are welcome.
