# RustQ — Roadmap

This document summarizes **RustQ**'s completed milestones and the planned work leading up to `v1.0.0`.

## Completed Releases & Milestones

### `v0.1.0` — Architectural Foundation, VM Lifecycle & Portable Runtime
- Modular Cargo workspace (`rustq-core`, `rustq-platform`, `rustq-qemu`, `rustq-runtime`, `rustq-ui`, `rustq-desktop`) built with `gpui 0.3.0` + `gpui_platform 0.3.0` and `#![forbid(unsafe_code)]`.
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

### `v0.4.0` — Secure Boot, POSIX `swtpm` Packaging & Runtime Channel
- Per-VM UEFI Secure Boot and TPM 2.0 (`swtpm`) integration, with relocatable `swtpm` bundling in Linux and macOS portable QEMU packages.
- Rolling `runtime-qemu` release channel with SHA-256 verified manifests and improved release note generation.

### `rustq-compat` Engine — Phases 0–4 (Completed on `dev`)
See [docs/COMPATIBILITY_ENGINE.md](COMPATIBILITY_ENGINE.md) for architectural details:
- **Phase 0 (Pure Solver & Live Probing)**: Pure `#![forbid(unsafe_code)]` `rustq-compat` crate with 6-axis lexicographic solver, `default-kb.toml`, `HostFactsProvider`, fingerprint-cached `ProcessQemuFactsProber`, portable JSON firmware relocation, and `compat_probe` CLI.
- **Phase 1 (Unified `LaunchPlan` IR)**: Retired legacy `HostCpuProfile`, wired `CompatServices` and `PlannedVmLauncher`, and unified VM start, restart, and UI command previews through a single `LaunchPlan`.
- **Phase 2 (Level 2 Diagnostics & Level 3 Safe Recovery)**: Declarative `[rules.symptom]` matching (`KB-001`..`KB-009`), strict `ConfidenceTier` guardrails, log sanitization, and single-variable non-cumulative `RecoverySession`.
- **Phase 3 (Win11 Assist ISO, Pure-Rust ISO Inspector & Remote KB Channel)**: 3-level pure-Rust ISO inspector (`iso_inspect.rs`), deterministic pure-Rust `autounattend.xml` assist ISO generator (`win11_assist.rs`) solving upstream Windows QEMU `CONFIG_TPM=n` (`KB-002`) and WHPX SMM limits (`KB-001`), 3-layer KB merge (`embedded < remote < local`) with `min_rustq_version` guard, and rolling `compat-kb` GitHub Actions publishing workflow.

- **Phase 3.5 (Compatibility Hardening)**: Strict UEFI enforcement for Windows 11, complete-probe machine/GPU/NIC/USB validation, partial-probe accelerator safeguards, low-RAM/1-vCPU Windows 11 preflight checks, and single-variable `AttachWin11Assist` recovery.
- **Phase 4 (Simple vs. Advanced UX, Live Diagnosis, Reversible Recovery & `compat-kb` Sync)**: Simple/Advanced mode toggle with `PolicyMode::Strict` override, legacy Secure Boot/TPM hint removal, any-ISO detection badges & 1-click profile alignment, differentiated 4-state pre-flight banners with 1-click fixes, collapsible `DecisionTrace` viewer, automatic Level 2 diagnosis + anonymized log copy, reversible Level 3 guided recovery trials, and silent + manual hot-reloadable `compat-kb` sync in Settings.

## Upcoming Milestones

### Cross-Platform Support, Official Runtime & `v1.0.0`
- **Full Linux support**: `/dev/kvm` and permission checks, standard XDG paths, and automated packaging (`.tar.gz` / AppImage + `.sha256`).
- **Full macOS support**: Hypervisor.framework (`hvf`) detection, native Apple Silicon (`aarch64`) / Intel (`x86_64`) support, and `.dmg` / `.tar.gz` packaging.
- **Official portable QEMU runtime**: SHA-256 verified portable runtime artifacts for one-click download and installation across Windows, Linux, and macOS.
- **`v1.0.0` stabilization**: end-to-end testing, accessibility and performance audits, and complete user documentation.
