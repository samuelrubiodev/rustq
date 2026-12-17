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

---

## 5. Zero-Friction Auxiliary Components (`swtpm` / TPM 2.0)

Users should never have to hunt for or manually compile auxiliary binaries just to boot a modern OS:

- **QEMU runtime**: Continues to be downloaded externally or imported as a portable package (keeping the RustQ repository lightweight and decoupled from upstream QEMU releases).
- **TPM 2.0 (`swtpm`)**: On Windows—where standard QEMU installers typically omit `swtpm.exe`—RustQ should make TPM 2.0 seamless in the future, either by **compiling and bundling `swtpm.exe` automatically in CI** inside the portable Windows artifact, or by **downloading a verified `swtpm` binary on demand** directly from the app.
