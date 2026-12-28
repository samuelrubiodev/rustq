# RustQ Architecture & Design Decisions

## Crate Dependency Graph

Dependencies are strictly acyclic and unidirectional. All 8 workspace crates inherit `unsafe_code = "deny"` from the root workspace: every crate except `rustq-platform` enforces `#![forbid(unsafe_code)]`, while `rustq-platform` permits narrowly scoped, `// SAFETY:`-documented `#[allow(unsafe_code)]` only where OS FFI genuinely requires it (e.g., `raw_keyboard.rs`):

```text
rustq-desktop
├── rustq-core
├── rustq-compat    ──▶ rustq-core
├── rustq-display
├── rustq-platform  ──▶ rustq-core, rustq-compat
├── rustq-qemu      ──▶ rustq-core, rustq-compat  (dev-dep: rustq-platform)
├── rustq-runtime   ──▶ rustq-core
└── rustq-ui        ──▶ rustq-core, rustq-compat, rustq-display, rustq-platform (keyboard helpers only)
```

Key boundaries:
- `rustq-core`, `rustq-display`, and `rustq-runtime` never depend on `rustq-compat`.
- `rustq-compat` is 100% pure (no `std::fs`, `std::process`, networking, or `#[cfg(target_os = "...")]`).
- `rustq-display` is a pure-Rust RFB/VNC 3.8 client with no dependency on GPUI or OS-specific crates (`#![forbid(unsafe_code)]`).
- `rustq-platform` is the only crate allowed to contain `#[cfg(target_os = "...")]` OS-specific implementations.
- `rustq-ui` never depends on `rustq-qemu`, spawns processes, or performs direct filesystem/QEMU side effects. Its dependency on `rustq-platform` is restricted to native keyboard capture helpers (`raw_keyboard` and `linux_xkb`); all other side effects go through traits in `rustq-core` and `rustq-compat`.

## Key Architectural Decisions (ADRs)

### ADR-001: Pure `gpui 0.3.0` + `gpui_platform 0.3.0`
GPUI moved to its standalone Apache-2.0 repository (`zed-industries/gpui`) with `0.3.0` on crates.io, splitting platform backends into `gpui_platform`. Building RustQ's component library directly on GPUI gives full ownership over the visual identity, custom frameless titlebar, and independently tuned Light and Dark palettes without inheriting opinionated third-party styles.

### ADR-002: Trait-Based Service Injection (`AppServices` & `CompatServices`)
All external interactions (`PlatformProvider`, `SettingsRepository`, `QemuDetector`, `RuntimeManager`, `MachineCatalog`, `DiskManager`, `VmProcessManager`, plus `HostFactsProvider`, `QemuFactsProber`, `IsoInspector`, `CompatEngine`, `PlannedVmLauncher`) are defined as traits in `rustq-core` and `rustq-compat` and wired in `apps/rustq-desktop/src/main.rs`. This keeps domain and solver logic unit-testable without real QEMU binaries or network access and guarantees that `rustq-ui` stays decoupled from OS and process execution details.

### ADR-003: Cross-Platform Encapsulation & Cached `HostFacts` Probing in `rustq-platform`
All OS-specific logic (executable `.exe` suffixes, well-known QEMU paths, accelerator availability, hybrid P+E CPU topology and ISA detection into `HostFacts`, and standard vs. portable directory resolution) lives inside `crates/rustq-platform/src/os.rs`, `facts.rs`, and `paths.rs`. Host hardware capabilities are probed via `HostFactsProvider` and cached to keep UI interactions responsive.

### ADR-004: Portable Mode via `portable.flag`
If `portable.flag` exists next to the executable, RustQ stores `settings.toml`, `machines/`, `cache/`, `compat-kb-*.toml`, and `runtime/qemu/` under `./data/`. Otherwise, it falls back to standard OS configuration and local data directories.

### ADR-005: Transparent, SHA-256 Verified Runtime & Remote KB Delivery
`rustq-runtime` pins expected QEMU portable archives in a versioned manifest (`schema_version = 1`) and requires streaming SHA-256 verification before extracting with zip-slip protection. The same integrity model powers the rolling `compat-kb` channel (`crates/rustq-runtime/src/compat_kb.rs`), verifying payload size, SHA-256 checksum, UTF-8 validity, TOML schema, and `min_rustq_version` before atomically installing `compat-kb-remote.toml`. RustQ never silently executes external `.exe` installers.

### ADR-006: Pure-Rust QMP Control, QEMU Probing & `LaunchPlan` Emission in `rustq-qemu`
`rustq-qemu` communicates with running VMs over a per-VM local TCP QMP port (`system_powerdown`, `system_reset`, `stop`, `cont`, `query-status`) and streams tagged logs into an in-memory circular buffer. It implements:
- `ProcessQemuFactsProber` with fingerprint-keyed disk caching (`qemu-probe-cache.toml`) and portable JSON firmware descriptor relocation (`share/firmware/*.json`).
- `DefaultIsoInspector`, a 3-level pure-Rust ISO inspector (ISO-9660/Joliet, UDF, GPT/MBR El Torito).
- `win11_assist.rs`, a deterministic pure-Rust ISO-9660 + Joliet generator for Windows 11 `autounattend.xml` assist media.
- `emit_launch_plan()` and `PlannedVmLauncher` on `LocalVmProcessManager`, ensuring UI previews and actual VM launches execute the exact same `LaunchPlan` (including combined `-bios ovmf-whpx.fd` on Windows WHPX when split `pflash` is unsupported).

### ADR-007: Pure Compatibility Engine (`rustq-compat`) & 3-Layer Declarative KB
Hardware, hypervisor, firmware, TPM, CPU, and guest OS compatibility rules are decoupled from UI and process code inside `crates/rustq-compat`. The engine implements a 6-axis lexicographic solver (Level 1), evidence-based symptom diagnostics with strict `ConfidenceTier` guardrails (Level 2), and safe single-variable recovery sessions (Level 3), driven by a 3-layer TOML Knowledge Base (`embedded < remote < local`). See [docs/COMPATIBILITY_ENGINE.md](COMPATIBILITY_ENGINE.md) for the full design and rule authoring reference.
