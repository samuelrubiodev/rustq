# RustQ

**RustQ** is a modern, GPU-accelerated desktop application for managing QEMU virtual machines, built with **Rust** and **GPUI** (`gpui 0.3.0` + `gpui_platform 0.3.0`).

> **Current Status — Phase 1 (Foundation):** RustQ currently provides the complete modular workspace, GPUI desktop shell, Light/Dark/Auto design system, Spanish/English localization, persisted settings (`settings.toml`), portable mode detection (`portable.flag`), 4-tier QEMU engine detection, transparent SHA-256 runtime manifest verification, and automated CI/Release pipelines. Virtual machine creation, disk provisioning, and VM execution are scheduled for Phase 2.

## Architecture

RustQ is organized as a Cargo Workspace with unidirectional dependencies and strict separation of responsibilities:

```text
rustq/
├── apps/
│   └── rustq-desktop/      # Composition root, logging, dependency injection
├── crates/
│   ├── rustq-core/         # Pure domain models, settings, validation, service traits
│   ├── rustq-platform/     # OS paths, portable.flag detection, accelerators, TOML persistence
│   ├── rustq-qemu/         # 4-tier QEMU detector, version parser, command builder
│   ├── rustq-runtime/      # Pinned version manifest, SHA-256 verifier, safe ZIP extractor
│   └── rustq-ui/           # GPUI views, design system, themes, SVG icons, i18n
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

## Phase 1 Capabilities

- **Modern GPUI Desktop Interface**: Custom frameless window titlebar, minimalist navigation sidebar, cohesive SVG iconography, and responsive async background tasks.
- **Independently Crafted Themes**: Light, Dark, and Automatic (OS-synchronized) palettes centralized in `rustq-ui::theme`.
- **Internationalization**: Full Spanish (`es`) and English (`en`) localization loaded from `resources/locales/` with live switching.
- **4-Tier QEMU Detection**: Checks (1) manual path, (2) portable `data/runtime/qemu`, (3) well-known OS paths, and (4) `PATH`, verifying both `qemu-system-x86_64` and `qemu-img` via `--version`.
- **Portable Distribution**: Detects `portable.flag` beside `RustQ.exe` to keep `data/settings.toml`, `data/machines/`, and `data/runtime/qemu/` self-contained.
- **Persisted Preferences**: Language, theme, window resolution vs. guest resolution (separate concepts), storage paths, auto-detect toggle, CPU/RAM/disk defaults, disk format (`qcow2`/`raw`), and acceleration backend.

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
