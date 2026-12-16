# RustQ Architecture & Design Decisions

## Crate Dependency Graph

Dependencies are strictly unidirectional:

```text
rustq-desktop
├── rustq-core
├── rustq-platform  ──▶ rustq-core
├── rustq-qemu      ──▶ rustq-core
├── rustq-runtime   ──▶ rustq-core
└── rustq-ui        ──▶ rustq-core
```

## Key Architectural Decisions (ADRs)

### ADR-001: Pure `gpui 0.3.0` + `gpui_platform 0.3.0`
GPUI moved to its standalone Apache-2.0 repository (`zed-industries/gpui`) with `0.3.0` on crates.io, splitting platform backends into `gpui_platform`. Building RustQ's component library directly on GPUI gives full ownership over the visual identity, custom frameless titlebar, and independently tuned Light and Dark palettes without inheriting opinionated third-party styles.

### ADR-002: Trait-Based Service Injection (`AppServices`)
All external interactions (`PlatformProvider`, `SettingsRepository`, `QemuDetector`, `RuntimeManager`, `MachineCatalog`) are defined as traits in `rustq-core` and wired in `apps/rustq-desktop/src/main.rs`. This keeps domain logic unit-testable without real QEMU binaries or network access and guarantees that `rustq-ui` stays decoupled from OS and process execution details.

### ADR-003: Cross-Platform Encapsulation in `rustq-platform`
Although Windows x64 is the initial target, all OS-specific logic (executable `.exe` suffixes, well-known QEMU paths, accelerator availability, and standard vs. portable directory resolution) lives inside `crates/rustq-platform/src/os.rs` and `paths.rs`. Adding full Linux or macOS support requires extending only `rustq-platform` and enabling additional matrix targets in `.github/workflows/release.yml`.

### ADR-004: Portable Mode via `portable.flag`
If `portable.flag` exists next to the executable, RustQ stores `settings.toml`, `machines/`, and `runtime/qemu/` under `./data/`. Otherwise, it falls back to standard OS configuration and local data directories.

### ADR-005: Transparent, Installer-Free Runtime Management
`rustq-runtime` pins expected QEMU portable archives in a versioned manifest (`schema_version = 1`) and requires streaming SHA-256 verification before extracting with zip-slip protection. RustQ never silently executes external `.exe` installers.
