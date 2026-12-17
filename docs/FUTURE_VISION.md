# RustQ — Future User Experience (UX) & Compatibility Vision

This document outlines the planned direction for future versions of **RustQ**, aiming to make virtual machines approachable for anyone without sacrificing the low-level control experienced users expect.

## Core Philosophy

> **The user decides which machine they want to run. RustQ decides how to configure it so it runs as well as possible on their hardware.**

For example, when someone wants to install **Windows 11**:

1. The user selects **Windows 11**.
2. RustQ analyzes the host hardware.
3. It detects CPU topology, architecture, memory, available accelerators, and processor features.
4. It checks the installed QEMU version and probes live environment capabilities.
5. It selects a validated, compatible configuration for that specific machine.
6. It verifies all prerequisites before launching.
7. It prepares and starts the virtual machine.

In **Simple Mode**, the user never needs to know what `-cpu`, `kernel-irqchip`, `pflash`, or `virtio-vga` mean. In **Advanced Mode**, every one of those parameters remains accessible and editable.

---

## 1. Clear Separation: Simple Mode vs. Advanced Mode

RustQ will provide a clean toggle (globally in **Settings** and/or per VM) between two levels of control:

- **Simple Mode (default)**:
  - Uses plain, guided language (*"Which system are you installing?"*, *"How many resources do you want to allocate?"*).
  - Hides low-level QEMU flags (`-cpu`, `kernel-irqchip`, raw QEMU arguments, full command preview).
  - Keeps everyday actions front and center: start, pause, shut down, snapshots, clone, and ISO switching.
- **Advanced Mode (Power User)**:
  - Unlocks the visual QEMU parameter studio, manual CPU model selection, `kernel-irqchip` control, Hyper-V enlightenments, custom flag chips, one-click diagnostic presets, exact command preview, and the live log console.
  - Preserves full transparency for debugging, experimenting, and fine-tuning complex VMs.

---

## 2. The Core Engine: `rustq-compat`

Rather than scattering ad-hoc workarounds across the UI or command builder, RustQ will introduce a dedicated, UI-independent compatibility engine (provisionally named **`rustq-compat`**) as a central piece of the workspace architecture.

`rustq-compat` evaluates three dimensions before producing a recommended configuration:

1. **Host Hardware**: CPU model, architecture, hybrid P+E core topology (Intel 12th–14th Gen / Core Ultra, AMD Ryzen/EPYC, Apple Silicon / ARM64), available RAM, exposed CPU flags, and hardware virtualization support.
2. **Operating System & Environment**: Host OS and build (Windows 10/11, Linux, macOS), WHPX/Hyper-V state, `/dev/kvm` or HVF permissions, drivers, and platform features.
3. **QEMU & Guest Environment**: Not only the QEMU version number, but **live probed capabilities** (`-machine help`, `-cpu help`, `-device help`, available OVMF/Secure Boot firmware, and `swtpm` availability), matched against the target guest OS requirements.

This allows two PCs running the same guest (such as Windows 11) to automatically receive different configurations whenever their CPUs, QEMU builds, or hypervisor environments require it.

> **Important guardrail**: Recommendations documented for QEMU/KVM must **never** be blindly transplanted onto Windows WHPX. KVM, WHPX, HVF, and TCG are distinct acceleration backends with different constraints and known limitations (including WHPX MMIO/SIMD and split-pflash/SMM caveats).

---

## 3. Proactive Error Handling (Three-Level Model)

Instead of letting QEMU fail with cryptic `stderr` messages, RustQ will handle errors across three progressive levels:

### Level 1 — Prevention (Pre-Flight Checks)
Before launching QEMU, verify every prerequisite that could cause a failure or boot hang:
- *Windows Hypervisor Platform* (WHPX) or `/dev/kvm` is missing or inaccessible.
- Required UEFI / Secure Boot OVMF firmware files are missing.
- The selected accelerator + CPU model combination is incompatible.
- A requested feature or device is not supported by the installed QEMU build.
- Requested RAM exceeds safely available host memory.
- TPM 2.0 (`swtpm`) is unavailable when the selected profile requires it.

### Level 2 — Evidence-Based Diagnostics
When a failure occurs, RustQ parses QEMU output and exit status instead of showing raw logs alone, presenting:
- **Detected issue** (plain-language summary, e.g., *"QEMU could not initialize WHPX acceleration"*).
- **Cause** — explicitly distinguishing between a **confirmed cause** and a **possible cause** based on actual evidence.
- **Proposed solution** — clear, actionable steps or a direct fix action (e.g., enabling *Windows Hypervisor Platform*).

### Level 3 — Safe Automatic Recovery
When a known boot failure or stall occurs, RustQ can offer or execute guided recovery by applying a validated fallback configuration and retrying the launch, strictly bounded by safety rules:
- Modify **only one variable at a time** so the effective fix is identifiable.
- Always **preserve the user's original configuration** (reversible at any time).
- **Never perform destructive changes** automatically (never touch virtual disks, NVRAM data, or snapshots without explicit consent).

---

## 4. Compatibility Knowledge Base

To learn from real-world QEMU issues without turning a single machine's workaround into a broken global rule, RustQ will maintain a structured, UI-independent **Compatibility Knowledge Base**.

Each entry captures:

| Field | Example |
| :--- | :--- |
| **Guest OS** | Windows 11 |
| **Accelerator** | WHPX |
| **Host CPU** | Intel Hybrid (P+E) |
| **QEMU** | Affected version / capability signature |
| **Issue** | Boot hang on TianoCore splash |
| **Configuration** | Incompatible CPU / irqchip profile |
| **Solution** | Validated alternative profile |
| **Status** | Reproduced / Fixed |

Every rule carries an explicit **confidence tier**:
- **Confirmed via testing** — verified directly in controlled test environments.
- **Reproduced by users** — consistently reported across multiple real-world setups.
- **Hypothesis pending validation** — tracked for investigation, never applied silently as a universal default.

### Documented Real-World Incidents (Seed Entries for `rustq-compat`)

#### KB-001: WHPX + Secure Boot OVMF (`edk2-x86_64-secure-code.fd`) Black Screen (`Display output is not active.`)

| Field | Details |
| :--- | :--- |
| **Guest OS** | Windows 11 (25H2 x64) / Any UEFI guest with Secure Boot enabled |
| **Accelerator** | WHPX (Windows Hypervisor Platform) |
| **Host CPU** | Observed on 13th Gen Intel Core i7-13620H (Intel Hybrid P+E), applies broadly to WHPX hosts |
| **QEMU** | QEMU 11.1.0 (Windows x64 portable, `edk2-x86_64-secure-code.fd` compiled with `SMM_REQUIRE=TRUE`) |
| **Issue** | QEMU window opens and stays stuck indefinitely on `Display output is not active.` before reaching the TianoCore UEFI splash screen (accompanied only by `warning: Ignoring request for interrupt vector 0`). |
| **Root Cause** | Upstream `edk2-x86_64-secure-code.fd` is built with `SMM_REQUIRE=TRUE` and requires `-machine q35,smm=on` plus split `cfi.pflash01` (`secure=on`). Because WHPX does not support SMM + split `pflash`, launching the Secure Boot firmware image via `-bios` without `smm=on` causes OVMF to halt immediately in early boot before GOP display initialization. |
| **Configuration** | `-machine q35 -accel whpx -bios ovmf-whpx-secboot.fd` (combined from `edk2-x86_64-secure-code.fd`) |
| **Current Workaround** | Under WHPX, fall back to standard non-SMM UEFI firmware (`edk2-x86_64-code.fd`) with a clear diagnostic warning so the VM boots (note: this disables Secure Boot under WHPX, so Windows 11 Setup reports Secure Boot as unsupported). Strict Secure Boot (`edk2-x86_64-secure-code.fd` + `q35,smm=on` + `pflash`) remains active under KVM and TCG. |
| **Status** | Reproduced & Mitigated (`64078d3` in `crates/rustq-qemu/src/runner.rs`); permanent WHPX Secure Boot solution planned |
| **Confidence Tier** | **Confirmed via testing** |

**Target `rustq-compat` Behavior & Long-Term Solutions for KB-001:**
- **Level 1 (Prevention)**: Before launch—and directly in the VM Hardware UI—detect `accelerator == WHPX && secure_boot == true`, clearly inform the user that upstream `edk2-x86_64-secure-code.fd` cannot boot under WHPX due to missing SMM + `pflash` support, and surface the active fallback or compatible firmware option.
- **Level 2 (Evidence-Based Diagnostics)**: If a user forces custom Secure Boot flags under WHPX and QEMU stalls with no display output, flag the confirmed cause (*Secure Boot OVMF firmware halted due to missing SMM under WHPX*) instead of leaving the user staring at `"Display output is not active."`.
- **Level 3 (Safe Automatic Recovery)**: Offer a one-click reversible fallback to standard UEFI (`edk2-x86_64-code.fd`) under WHPX, or switching to TCG when strict SMM-enforced Secure Boot is mandatory, while preserving the original VM specification.
- **Long-Term WHPX Solution A (Non-SMM Secure Boot OVMF)**: Build and bundle a custom OVMF firmware in the `runtime-qemu` channel compiled with `-DSECURE_BOOT_ENABLE=TRUE -DSMM_REQUIRE=FALSE` and pre-enrolled Microsoft UEFI keys, allowing Windows 11 to pass its Secure Boot capability check under WHPX without requiring SMM.
- **Long-Term WHPX Solution B (Zero-Friction Windows 11 Setup Assist)**: When creating a Windows 11 VM on WHPX without TPM 2.0 or Secure Boot available, optionally attach an auto-generated virtual floppy/ISO containing `autounattend.xml` (`BypassTPMCheck` / `BypassSecureBootCheck` under `LabConfig`) so users never have to open `regedit` manually.

#### KB-002: Upstream QEMU Disables TPM 2.0 Emulation on Windows Hosts (`CONFIG_TPM=n`)

| Field | Details |
| :--- | :--- |
| **Guest OS** | Windows 11 / Any guest requesting emulated TPM 2.0 on a Windows host |
| **Accelerator** | All Windows accelerators (WHPX, TCG) |
| **Host CPU** | All Windows x64 hosts |
| **QEMU** | Upstream QEMU for Windows (`meson.build` line 224: `have_tpm = get_option('tpm').require(host_os != 'windows', error_message: 'TPM emulation only available on POSIX systems')`) |
| **Issue** | Upstream QEMU explicitly disables `CONFIG_TPM` on Windows builds. Even if a `swtpm.exe` binary were compiled separately, `qemu-system-x86_64.exe` on Windows does not compile in `-tpmdev emulator`, `tpm-crb`, or `tpm-tis`, so Windows 11 Setup fails the TPM 2.0 requirement check. |
| **Root Cause** | Upstream QEMU restricts TPM emulation (`backends/tpm/tpm_emulator.c`) to POSIX hosts (Linux and macOS). |
| **Configuration** | `-tpmdev emulator,id=tpm0,chardev=chrtpm -device tpm-crb,tpmdev=tpm0` on Windows hosts |
| **Solution** | On **Linux and macOS**, bundle `swtpm` directly inside the portable `runtime-qemu` packages so TPM 2.0 works out of the box. On **Windows**, have `rustq-compat` surface this upstream QEMU limitation clearly (instead of asking for a non-existent `swtpm.exe`) and offer automatic `autounattend.xml` Windows 11 setup bypass media. |
| **Status** | Confirmed in upstream QEMU source; Linux/macOS `swtpm` bundling implemented; Windows `rustq-compat` handling planned next |
| **Confidence Tier** | **Confirmed via testing** |

---

## 5. Zero-Friction Auxiliary Components (`swtpm` / TPM 2.0 & Windows 11 Assist)

Users should never have to hunt for or manually compile auxiliary binaries just to boot a modern OS:

- **Portable QEMU + `swtpm` runtime channel**:
  - **Linux & macOS (POSIX)**: The `runtime-qemu` channel bundles both relocatable QEMU and **`swtpm`** (with all shared libraries) inside the portable ZIP, giving users 1-click TPM 2.0 with zero manual setup.
  - **Windows**: Because upstream QEMU disables `CONFIG_TPM` on Windows (`KB-002`) and WHPX lacks SMM + `pflash` for upstream Secure Boot (`KB-001`), `rustq-compat` will handle Windows 11 installations seamlessly via a built-in, zero-dependency **`autounattend.xml` bypass ISO generator** (and clear platform capability notices in the UI).
