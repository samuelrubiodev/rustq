# RustQ

**RustQ** is a modern, GPU-accelerated desktop application for managing QEMU virtual machines, built with **Rust** and **GPUI** (`gpui 0.3.0` + `gpui_platform 0.3.0`).

> **Current Status — Phase 2 (VM Provisioning & Lifecycle):** RustQ now supports creating virtual machines with real `qemu-img` virtual disks (`qcow2` / `raw`), attaching installation ISO images via native OS dialogs, persisting machine definitions in `<vm_storage_dir>/<id>/vm.toml`, previewing the exact `qemu-system-*` command line, and starting, stopping, and deleting machines directly from the Dashboard.

## Architecture

RustQ is organized as a Cargo Workspace with unidirectional dependencies and strict separation of responsibilities:

```text
rustq/
├── apps/
│   └── rustq-desktop/      # Composition root, logging, dependency injection
├── crates/
│   ├── rustq-core/         # Pure domain models, settings, validation, service traits
│   ├── rustq-platform/     # OS paths, portable.flag, accelerators, TOML settings & VM catalog
│   ├── rustq-qemu/         # 4-tier QEMU detector, qemu-img disk manager, command builder & VM runner
│   ├── rustq-runtime/      # Pinned version manifest, SHA-256 verifier, safe ZIP extractor
│   └── rustq-ui/           # GPUI views, design system, themes, TextInput, SVG icons, i18n
├── resources/
│   ├── icons/              # Unified SVG icon family
│   └── locales/            # es.toml and en.toml translations
├── docs/
│   ├── architecture.md     # Architectural decisions & dependency rules
│   └── development.md      # Build, run, and test instructions (Windows 11 & Linux)
└── .github/workflows/
    ├── ci.yml              # Format, check, clippy, test, release build & Windows portable ZIP
    └── release.yml         # Tagged portable releases
```

## Capabilities

- **Modern GPUI Desktop Interface**: Custom frameless window titlebar, minimalist navigation sidebar, cohesive SVG iconography, native OS file/folder pickers, and responsive async background tasks.
- **VM Creation & Provisioning**: Interactive creation flow pre-filled from saved defaults, real `qemu-img create` disk provisioning, optional ISO attachment, and live `qemu-system-*` command preview.
- **VM Lifecycle & Persistent Catalog**: Stores each VM in `<vm_storage_dir>/<id>/vm.toml`, tracks live QEMU process states (`Running` / `Stopped`), and supports Start, Stop, and two-step Delete confirmation directly from the Dashboard.
- **Independently Crafted Themes**: Light, Dark, and Automatic (OS-synchronized) palettes centralized in `rustq-ui::theme`.
- **Internationalization**: Full Spanish (`es`) and English (`en`) localization loaded from `resources/locales/` with live switching.
- **4-Tier QEMU Detection**: Checks (1) manual path, (2) portable `data/runtime/qemu`, (3) well-known OS paths, and (4) `PATH`, verifying both `qemu-system-x86_64` and `qemu-img` via `--version`.
- **Portable Distribution**: Detects `portable.flag` beside `RustQ.exe` to keep `data/settings.toml`, `data/machines/`, and `data/runtime/qemu/` self-contained.

## Quick Start

```bash
# Check formatting, lints, and unit tests
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked

# Run the desktop application
cargo run -p rustq-desktop
```

See [docs/development.md](docs/development.md) for Windows 11 and Linux prerequisites, and [docs/architecture.md](docs/architecture.md) for architectural decisions.
