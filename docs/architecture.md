# RustQ Architecture & Design Decisions

## Crate Dependency Graph

Dependencies are strictly unidirectional and all crates enforce `#![forbid(unsafe_code)]`:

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
All external interactions (`PlatformProvider`, `SettingsRepository`, `QemuDetector`, `RuntimeManager`, `MachineCatalog`, `DiskManager`, `VmProcessManager`) are defined as traits in `rustq-core` and wired in `apps/rustq-desktop/src/main.rs`. This keeps domain logic unit-testable without real QEMU binaries or network access and guarantees that `rustq-ui` stays decoupled from OS and process execution details.

### ADR-003: Cross-Platform Encapsulation & Cached Probing in `rustq-platform`
All OS-specific logic (executable `.exe` suffixes, well-known QEMU paths, accelerator availability, host CPU brand detection into `HostCpuProfile`, and standard vs. portable directory resolution) lives inside `crates/rustq-platform/src/os.rs` and `paths.rs`. Host hardware capabilities are probed once and cached via `OnceLock` to keep UI interactions responsive.

### ADR-004: Portable Mode via `portable.flag`
If `portable.flag` exists next to the executable, RustQ stores `settings.toml`, `machines/`, and `runtime/qemu/` under `./data/`. Otherwise, it falls back to standard OS configuration and local data directories.

### ADR-005: Transparent, Installer-Free Runtime Management
`rustq-runtime` pins expected QEMU portable archives in a versioned manifest (`schema_version = 1`) and requires streaming SHA-256 verification before extracting with zip-slip protection. RustQ never silently executes external `.exe` installers.

### ADR-006: Pure-Rust QMP Control & WHPX Compatibility Layer in `rustq-qemu`
`rustq-qemu` communicates with running VMs over a per-VM local TCP QMP port (`system_powerdown`, `system_reset`, `stop`, `cont`, `query-status`) and streams `stdout`/`stderr` into an in-memory circular log buffer. Under Windows WHPX, UEFI machines boot through a per-VM combined `-bios ovmf-whpx.fd` (`VARS` + `CODE`) image to avoid split `if=pflash` MMIO hangs, and `HostCpuProfile` selects safe default `-cpu` models (such as `Westmere,-svm,-vmx,-tsc-deadline,-arat` on Intel hybrid P+E CPUs) while keeping WHPX's in-kernel interrupt controller enabled by default for modern QEMU and Windows 11.
