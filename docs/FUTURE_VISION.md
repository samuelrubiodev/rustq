# RustQ — Future User Experience (UX) Vision

This document outlines the planned direction for future versions of **RustQ**, aiming to make virtual machines approachable for anyone without sacrificing the low-level control experienced users expect.

## 1. User-Friendly Experience by Default (Simple Mode)

RustQ's default workflow should let users create and run virtual machines without requiring QEMU internals or virtualization jargon (`-cpu`, `pflash`, `kernel-irqchip`, `virtio-vga`, `q35`, etc.):

- **Clear, guided language**: straightforward prompts such as *"Which system are you installing?"* and *"How many resources do you want to allocate?"*, paired with brief, plain-language explanations.
- **Frictionless optimal defaults**: ready-to-boot configurations in one click tailored to the chosen OS profile (Windows, Linux Desktop, Linux Server, Light Lab) and the host machine's actual hardware.
- **Everyday actions front and center**: start, pause, shut down, take a restore point (snapshot), clone, or swap an ISO without exposing internal flags.

## 2. Comprehensive Auto-Detection & Proactive Error Prevention

Instead of waiting for QEMU to fail with cryptic console errors, RustQ will evolve toward a **preventive diagnostics and auto-healing engine**:

- **Full host environment detection**:
  - Exact host OS and build (Windows 10 vs. Windows 11, Linux KVM, macOS HVF).
  - Installed QEMU version (to apply or skip version-specific workarounds, such as behavioral differences across QEMU 9.x, 10.x, and 11.x).
  - CPU architecture and topology (Intel hybrid P+E, standard Intel, AMD Ryzen/EPYC, Apple Silicon / ARM64).
  - Hypervisor availability and permissions (WHPX/Hyper-V enabled on Windows, `/dev/kvm` access on Linux).
  - Automatic ISO inspection (Windows 11, Linux distributions, etc.) to configure UEFI/BIOS firmware, boot order, and baseline CPU/RAM requirements.
- **Pre-Flight Checks**:
  - Verify before launching QEMU that OVMF firmware is present, disk and ISO paths are accessible, allocated RAM is safe, and the accelerator + QEMU version + CPU combination is known-good.
  - Surface plain-language guidance whenever a system prerequisite is missing (for example, enabling *Windows Hypervisor Platform*) with direct steps to resolve it.
- **Automatic Error Analysis (Auto-Healing)**:
  - Recognize known `stderr` failure patterns and boot stalls automatically (such as `VP exit code 4`, `pflash` failures, CPU model incompatibilities, or missing hardware acceleration).
  - Present a clear diagnosis with a **"Apply recommended fix & retry"** button instead of forcing the user to research QEMU flags.

## 3. Clear Separation: Simple Mode vs. Advanced Mode

RustQ will provide a clean toggle (globally in **Settings** and/or per VM) between two levels of control:

- **Simple Mode (default)**:
  - Hides low-level technical details (`-cpu`, `kernel-irqchip`, raw QEMU arguments, full command preview).
  - Keeps everything managed automatically by RustQ's compatibility engine.
- **Advanced Mode (Power User)**:
  - Unlocks the visual QEMU parameter studio, manual CPU model selection, `kernel-irqchip` control, Hyper-V enlightenments, custom flag chips, one-click diagnostic presets, exact command preview, and the detailed live log console.
  - Enables full transparency for debugging, experimenting, and fine-tuning complex VMs.
