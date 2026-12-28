use std::collections::BTreeSet;
use std::path::PathBuf;

use rustq_compat::facts::{AcceleratorAvailability, AcceleratorProbe};
use rustq_compat::{
    AccelBits, AuxMediaPlan, BinaryFingerprint, CompatEngine, CompatRequest, CpuFeatureBits,
    CpuTopology, CpuVendor, DefaultCompatEngine, DeviceBits, DiagnosticSeverity, DisplayBackend,
    DisplayBits, FirmwareArtifact, FirmwareDeliveryBits, FirmwareMetaSource, FirmwarePlan,
    HostCpuFacts, HostFacts, HostMemoryFacts, HostOsInfo, IsaLevel, KvmAccessState,
    LaunchReadiness, PolicyMode, ProbeCompleteness, QemuFacts, RecoveryMutation, SemVer,
    SwtpmFacts, TpmBackendBits, TriState, apply_mutation,
};
use rustq_core::{
    AcceleratorKind, Architecture, AssistMediaPolicy, BootOrder, DiskFormat, FirmwareMode,
    GuestOsProfile, NetworkConfig, NetworkMode, NicModel, QemuTuningConfig, Resolution,
    SecurityConfig, VmSpec,
};

fn base_spec(name: &str) -> VmSpec {
    VmSpec {
        id: name.to_lowercase().replace(' ', "-"),
        name: name.to_string(),
        architecture: Architecture::X86_64,
        cpu_cores: 4,
        memory_mib: 4096,
        disk_path: PathBuf::from("disk.qcow2"),
        disk_format: DiskFormat::Qcow2,
        disk_size_gib: 64,
        iso_path: None,
        accelerator: AcceleratorKind::Auto,
        guest_resolution: Resolution::new(1920, 1080),
        auto_guest_resolution: true,
        clipboard_sharing: true,
        extra_disks: Vec::new(),
        firmware: FirmwareMode::Uefi,
        boot_order: BootOrder::default(),
        network: NetworkConfig::default(),
        qemu_tuning: QemuTuningConfig::default(),
        security: SecurityConfig::default(),
        guest_os: GuestOsProfile::Windows11,
    }
}

fn win11_spec() -> VmSpec {
    let mut spec = base_spec("Win11 Hardening");
    spec.guest_os = GuestOsProfile::Windows11;
    spec.security.secure_boot = true;
    spec.security.tpm_enabled = true;
    spec.security.win11_assist = AssistMediaPolicy::Auto;
    spec
}

fn linux_spec() -> VmSpec {
    let mut spec = base_spec("Linux Hardening");
    spec.guest_os = GuestOsProfile::LinuxModern;
    spec.security.secure_boot = false;
    spec.security.tpm_enabled = false;
    spec.cpu_cores = 2;
    spec.memory_mib = 2048;
    spec
}

fn host_linux_kvm() -> HostFacts {
    HostFacts {
        os: HostOsInfo::Linux {
            kernel: Some(SemVer::new(6, 8, 0)),
            kvm_access: KvmAccessState::Accessible,
        },
        arch: Architecture::X86_64,
        cpu: HostCpuFacts {
            vendor: CpuVendor::Intel,
            topology: CpuTopology::Uniform {
                logical_cpus: 16,
                physical_cores: Some(8),
            },
            isa_level: IsaLevel::X86V3,
            features: CpuFeatureBits::SSE4_2
                .union(CpuFeatureBits::POPCNT)
                .union(CpuFeatureBits::AVX2),
            logical_cpus: 16,
            brand_string: Some("Intel Core i7".to_string()),
        },
        memory: HostMemoryFacts {
            total_mib: Some(32768),
            available_mib: Some(24000),
        },
        accelerators: vec![
            AcceleratorProbe {
                kind: AcceleratorKind::Kvm,
                availability: AcceleratorAvailability::Available,
            },
            AcceleratorProbe {
                kind: AcceleratorKind::Tcg,
                availability: AcceleratorAvailability::Available,
            },
        ],
    }
}

fn host_windows_whpx() -> HostFacts {
    HostFacts {
        os: HostOsInfo::Windows {
            build: Some(26200),
            whpx_enabled: TriState::Yes,
        },
        arch: Architecture::X86_64,
        cpu: HostCpuFacts {
            vendor: CpuVendor::Intel,
            topology: CpuTopology::Hybrid {
                logical_cpus: 16,
                p_cores: Some(6),
                e_cores: Some(4),
            },
            isa_level: IsaLevel::X86V3,
            features: CpuFeatureBits::SSE4_2.union(CpuFeatureBits::AVX2),
            logical_cpus: 16,
            brand_string: Some("13th Gen Intel Core i7-13620H".to_string()),
        },
        memory: HostMemoryFacts {
            total_mib: Some(16384),
            available_mib: Some(12000),
        },
        accelerators: vec![
            AcceleratorProbe {
                kind: AcceleratorKind::Whpx,
                availability: AcceleratorAvailability::Available,
            },
            AcceleratorProbe {
                kind: AcceleratorKind::Tcg,
                availability: AcceleratorAvailability::Available,
            },
        ],
    }
}

fn standard_uefi_fw() -> FirmwareArtifact {
    FirmwareArtifact {
        id: "60-edk2-x86_64".to_string(),
        arch: Architecture::X86_64,
        code_path: PathBuf::from("/usr/share/edk2/OVMF_CODE.fd"),
        vars_template_path: Some(PathBuf::from("/usr/share/edk2/OVMF_VARS.fd")),
        secure_boot: false,
        requires_smm: false,
        enrolled_ms_keys: false,
        delivery_modes: FirmwareDeliveryBits::SPLIT_PFLASH
            .union(FirmwareDeliveryBits::COMBINED_BIOS),
        metadata_source: FirmwareMetaSource::QemuJsonDescriptor,
    }
}

fn secure_uefi_fw() -> FirmwareArtifact {
    FirmwareArtifact {
        id: "50-edk2-x86_64-secure".to_string(),
        arch: Architecture::X86_64,
        code_path: PathBuf::from("/usr/share/edk2/OVMF_CODE.secboot.fd"),
        vars_template_path: Some(PathBuf::from("/usr/share/edk2/OVMF_VARS.secboot.fd")),
        secure_boot: true,
        requires_smm: true,
        enrolled_ms_keys: true,
        delivery_modes: FirmwareDeliveryBits::SPLIT_PFLASH,
        metadata_source: FirmwareMetaSource::QemuJsonDescriptor,
    }
}

fn full_qemu_x86() -> QemuFacts {
    QemuFacts {
        fingerprint: BinaryFingerprint {
            path: PathBuf::from("/usr/bin/qemu-system-x86_64"),
            size_bytes: 15_000_000,
            mtime_unix_secs: 1_700_000_000,
        },
        version: SemVer::new(10, 0, 0),
        target_arch: Architecture::X86_64,
        completeness: ProbeCompleteness::Complete,
        accelerators: AccelBits::KVM.union(AccelBits::WHPX).union(AccelBits::TCG),
        machines: BTreeSet::from(["q35".to_string(), "pc".to_string()]),
        cpu_models: BTreeSet::from([
            "host".to_string(),
            "max".to_string(),
            "Westmere".to_string(),
            "Haswell".to_string(),
        ]),
        devices: DeviceBits::VIRTIO_VGA
            .union(DeviceBits::BOCHS_DISPLAY)
            .union(DeviceBits::VGA)
            .union(DeviceBits::VIRTIO_NET_PCI)
            .union(DeviceBits::E1000)
            .union(DeviceBits::RTL8139)
            .union(DeviceBits::TPM_CRB)
            .union(DeviceBits::TPM_TIS)
            .union(DeviceBits::QEMU_XHCI)
            .union(DeviceBits::USB_TABLET)
            .union(DeviceBits::USB_KBD),
        tpm_backends: TpmBackendBits::EMULATOR,
        displays: DisplayBits::GTK.union(DisplayBits::SDL),
        firmwares: vec![secure_uefi_fw(), standard_uefi_fw()],
        swtpm: Some(SwtpmFacts {
            binary_path: PathBuf::from("/usr/bin/swtpm"),
            version: Some(SemVer::new(0, 8, 1)),
        }),
        has_chardev_qemu_vdagent: false,
    }
}

/// 1. Win11 without any compatible UEFI firmware -> Blocked + COMPAT-FW-NONE (Blocker), never Warning + LegacyBios.
#[test]
fn h1_win11_without_uefi_firmware_blocks_even_in_automatic() {
    let engine = DefaultCompatEngine::new();
    let host = host_windows_whpx();
    let mut qemu = full_qemu_x86();
    qemu.firmwares.clear();
    let spec = win11_spec();

    let res = engine.resolve(&CompatRequest {
        host: &host,
        qemu: &qemu,
        spec: &spec,
        iso_facts: None,
        policy: PolicyMode::Automatic,
    });

    assert_eq!(res.readiness, LaunchReadiness::Blocked);
    let fw_diag = res
        .diagnostics
        .iter()
        .find(|d| d.code == "COMPAT-FW-NONE")
        .expect("COMPAT-FW-NONE must be emitted");
    assert_eq!(fw_diag.severity, DiagnosticSeverity::Blocker);

    let fw_axis = res
        .trace
        .axes
        .iter()
        .find(|a| a.axis == "firmware")
        .expect("firmware axis must be recorded");
    assert_eq!(fw_axis.selected, None);
}

/// 2. Win11 + WHPX + standard UEFI firmware still resolves CombinedBios (non-SMM) cleanly.
#[test]
fn h2_win11_whpx_with_standard_uefi_resolves_combined_bios() {
    let engine = DefaultCompatEngine::new();
    let host = host_windows_whpx();
    let mut qemu = full_qemu_x86();
    qemu.tpm_backends = TpmBackendBits::EMPTY;
    qemu.swtpm = None;
    let spec = win11_spec();

    let res = engine.resolve(&CompatRequest {
        host: &host,
        qemu: &qemu,
        spec: &spec,
        iso_facts: None,
        policy: PolicyMode::Automatic,
    });

    assert_eq!(res.readiness, LaunchReadiness::ReadyWithAdaptations);
    assert!(matches!(
        res.plan.firmware,
        FirmwarePlan::CombinedBios { secure: false, .. }
    ));
}

/// 3. Complete machine probe with no compatible machine -> Blocked + COMPAT-MACHINE-NONE.
#[test]
fn h3_missing_machine_in_complete_probe_blocks_with_diagnostic() {
    let engine = DefaultCompatEngine::new();
    let host = host_linux_kvm();
    let mut qemu = full_qemu_x86();
    qemu.machines = BTreeSet::from(["microvm".to_string(), "isapc".to_string()]);
    let spec = linux_spec();

    let res = engine.resolve(&CompatRequest {
        host: &host,
        qemu: &qemu,
        spec: &spec,
        iso_facts: None,
        policy: PolicyMode::Automatic,
    });

    assert_eq!(res.readiness, LaunchReadiness::Blocked);
    let diag = res
        .diagnostics
        .iter()
        .find(|d| d.code == "COMPAT-MACHINE-NONE")
        .expect("COMPAT-MACHINE-NONE must be emitted");
    assert_eq!(diag.severity, DiagnosticSeverity::Blocker);

    let axis = res
        .trace
        .axes
        .iter()
        .find(|a| a.axis == "machine")
        .expect("machine axis must be recorded");
    assert_eq!(axis.selected, None);
}

/// 4. Missing virtio-vga falls back to bochs-display/VGA with Adaptation; no GPU at all -> Blocker.
#[test]
fn h4_gpu_fallback_and_missing_gpu_blocker() {
    let engine = DefaultCompatEngine::new();
    let host = host_linux_kvm();
    let spec = linux_spec();

    // Case A: virtio-vga absent, bochs-display present -> fallback to bochs-display
    let mut qemu_bochs = full_qemu_x86();
    qemu_bochs.devices = DeviceBits::BOCHS_DISPLAY
        .union(DeviceBits::VIRTIO_NET_PCI)
        .union(DeviceBits::QEMU_XHCI)
        .union(DeviceBits::USB_TABLET)
        .union(DeviceBits::USB_KBD);
    let res_bochs = engine.resolve(&CompatRequest {
        host: &host,
        qemu: &qemu_bochs,
        spec: &spec,
        iso_facts: None,
        policy: PolicyMode::Automatic,
    });
    assert_eq!(res_bochs.plan.devices.gpu_device, "bochs-display");
    assert_eq!(res_bochs.readiness, LaunchReadiness::ReadyWithAdaptations);
    assert!(res_bochs.diagnostics.iter().any(
        |d| d.code == "COMPAT-DEV-GPU-FALLBACK" && d.severity == DiagnosticSeverity::Adaptation
    ));

    // Case B: no supported GPU present -> Blocker
    let mut qemu_no_gpu = full_qemu_x86();
    qemu_no_gpu.devices = DeviceBits::VIRTIO_NET_PCI.union(DeviceBits::QEMU_XHCI);
    let res_none = engine.resolve(&CompatRequest {
        host: &host,
        qemu: &qemu_no_gpu,
        spec: &spec,
        iso_facts: None,
        policy: PolicyMode::Automatic,
    });
    assert_eq!(res_none.readiness, LaunchReadiness::Blocked);
    assert!(
        res_none.diagnostics.iter().any(
            |d| d.code == "COMPAT-DEV-GPU-MISSING" && d.severity == DiagnosticSeverity::Blocker
        )
    );
}

/// 5. Missing requested NIC falls back in Automatic (Adaptation) and blocks in Strict (Blocker).
#[test]
fn h5_nic_fallback_in_automatic_and_blocker_in_strict() {
    let engine = DefaultCompatEngine::new();
    let host = host_linux_kvm();
    let mut qemu = full_qemu_x86();
    qemu.devices = DeviceBits::VIRTIO_VGA
        .union(DeviceBits::E1000)
        .union(DeviceBits::QEMU_XHCI)
        .union(DeviceBits::USB_TABLET)
        .union(DeviceBits::USB_KBD);

    let mut spec = linux_spec();
    spec.network.mode = NetworkMode::UserNat;
    spec.network.model = NicModel::VirtioNet;

    let res_auto = engine.resolve(&CompatRequest {
        host: &host,
        qemu: &qemu,
        spec: &spec,
        iso_facts: None,
        policy: PolicyMode::Automatic,
    });
    assert_eq!(res_auto.plan.devices.network.model, NicModel::E1000);
    assert_eq!(res_auto.readiness, LaunchReadiness::ReadyWithAdaptations);
    assert!(res_auto.diagnostics.iter().any(
        |d| d.code == "COMPAT-DEV-NIC-FALLBACK" && d.severity == DiagnosticSeverity::Adaptation
    ));

    let res_strict = engine.resolve(&CompatRequest {
        host: &host,
        qemu: &qemu,
        spec: &spec,
        iso_facts: None,
        policy: PolicyMode::Strict,
    });
    assert_eq!(res_strict.readiness, LaunchReadiness::Blocked);
    assert!(
        res_strict.diagnostics.iter().any(
            |d| d.code == "COMPAT-DEV-NIC-MISSING" && d.severity == DiagnosticSeverity::Blocker
        )
    );
}

/// 6. USB devices absent in complete probe -> usb_controller/tablet/kbd set to false in DevicePlan.
#[test]
fn h6_missing_usb_devices_disable_usb_flags_in_device_plan() {
    let engine = DefaultCompatEngine::new();
    let host = host_linux_kvm();
    let mut qemu = full_qemu_x86();
    qemu.devices = DeviceBits::VIRTIO_VGA.union(DeviceBits::VIRTIO_NET_PCI);
    let spec = linux_spec();

    let res = engine.resolve(&CompatRequest {
        host: &host,
        qemu: &qemu,
        spec: &spec,
        iso_facts: None,
        policy: PolicyMode::Automatic,
    });

    assert!(!res.plan.devices.usb_controller);
    assert!(!res.plan.devices.usb_tablet);
    assert!(!res.plan.devices.usb_kbd);
}

/// 7. Partial probe where `-accel help` failed does NOT discard KVM/WHPX as unsupported by QEMU.
#[test]
fn h7_partial_probe_failed_accel_does_not_reject_host_accelerator() {
    let engine = DefaultCompatEngine::new();
    let host = host_linux_kvm();
    let mut qemu = full_qemu_x86();
    qemu.completeness = ProbeCompleteness::Partial {
        failed_probes: vec!["-accel help".to_string()],
    };
    qemu.accelerators = AccelBits::EMPTY;
    let spec = linux_spec();

    let res = engine.resolve(&CompatRequest {
        host: &host,
        qemu: &qemu,
        spec: &spec,
        iso_facts: None,
        policy: PolicyMode::Automatic,
    });

    assert_eq!(res.plan.accelerator, AcceleratorKind::Kvm);
}

/// 8. AcceleratorAvailability::Unknown is not rejected as Unavailable, but confirmed Available is preferred.
#[test]
fn h8_unknown_accelerator_not_rejected_but_prefers_confirmed_available() {
    let engine = DefaultCompatEngine::new();
    let mut host = host_windows_whpx();
    host.accelerators = vec![
        AcceleratorProbe {
            kind: AcceleratorKind::Whpx,
            availability: AcceleratorAvailability::Unknown {
                reason: "CIM query timed out".to_string(),
            },
        },
        AcceleratorProbe {
            kind: AcceleratorKind::Tcg,
            availability: AcceleratorAvailability::Available,
        },
    ];
    let qemu = full_qemu_x86();
    let spec = linux_spec();

    // Auto mode prefers confirmed Available (TCG) over Unknown (WHPX), while WHPX remains a runner-up (not rejected).
    let res_auto = engine.resolve(&CompatRequest {
        host: &host,
        qemu: &qemu,
        spec: &spec,
        iso_facts: None,
        policy: PolicyMode::Automatic,
    });
    assert_eq!(res_auto.plan.accelerator, AcceleratorKind::Tcg);
    let accel_axis = res_auto
        .trace
        .axes
        .iter()
        .find(|a| a.axis == "accelerator")
        .unwrap();
    assert!(accel_axis.runner_ups.iter().any(|r| r.id == "whpx"));
    assert!(!accel_axis.rejected.iter().any(|r| r.id == "whpx"));

    // Pinning WHPX succeeds without COMPAT-ACCEL-PINNED rejection and emits COMPAT-ACCEL-UNVERIFIED.
    let mut pinned_spec = linux_spec();
    pinned_spec.accelerator = AcceleratorKind::Whpx;
    let res_pinned = engine.resolve(&CompatRequest {
        host: &host,
        qemu: &qemu,
        spec: &pinned_spec,
        iso_facts: None,
        policy: PolicyMode::Strict,
    });
    assert_eq!(res_pinned.plan.accelerator, AcceleratorKind::Whpx);
    assert!(
        res_pinned
            .diagnostics
            .iter()
            .any(|d| d.code == "COMPAT-ACCEL-UNVERIFIED")
    );
    assert!(
        !res_pinned
            .diagnostics
            .iter()
            .any(|d| d.code == "COMPAT-ACCEL-PINNED")
    );
}

/// 9. Win11 with cpu_cores = 1 emits PREFLIGHT-VCPU-BELOW-GUEST-MIN (Warning).
#[test]
fn h9_win11_single_vcpu_emits_preflight_warning() {
    let engine = DefaultCompatEngine::new();
    let host = host_linux_kvm();
    let qemu = full_qemu_x86();
    let mut spec = win11_spec();
    spec.cpu_cores = 1;

    let res = engine.resolve(&CompatRequest {
        host: &host,
        qemu: &qemu,
        spec: &spec,
        iso_facts: None,
        policy: PolicyMode::Automatic,
    });

    assert!(res.diagnostics.iter().any(|d| {
        d.code == "PREFLIGHT-VCPU-BELOW-GUEST-MIN" && d.severity == DiagnosticSeverity::Warning
    }));
}

/// 10. Win11 with native TPM + Secure Boot OK but RAM < 4096 MiB attaches Win11UnattendIso in Auto
///     and suppresses it when AssistMediaPolicy::Disable.
#[test]
fn h10_win11_low_ram_attaches_assist_iso_in_auto_and_respects_disable() {
    let engine = DefaultCompatEngine::new();
    let host = host_linux_kvm();
    let qemu = full_qemu_x86();

    let mut spec_auto = win11_spec();
    spec_auto.memory_mib = 2048;
    spec_auto.security.win11_assist = AssistMediaPolicy::Auto;

    let res_auto = engine.resolve(&CompatRequest {
        host: &host,
        qemu: &qemu,
        spec: &spec_auto,
        iso_facts: None,
        policy: PolicyMode::Automatic,
    });
    assert!(
        res_auto
            .plan
            .auxiliary_media
            .contains(&AuxMediaPlan::Win11UnattendIso {
                bypass_tpm: false,
                bypass_secboot: false,
                bypass_ram: true,
                bypass_cpu: true,
            })
    );
    assert_eq!(res_auto.readiness, LaunchReadiness::ReadyWithAdaptations);

    let mut spec_disabled = spec_auto.clone();
    spec_disabled.security.win11_assist = AssistMediaPolicy::Disable;
    let res_disabled = engine.resolve(&CompatRequest {
        host: &host,
        qemu: &qemu,
        spec: &spec_disabled,
        iso_facts: None,
        policy: PolicyMode::Automatic,
    });
    assert!(res_disabled.plan.auxiliary_media.is_empty());
    assert!(
        res_disabled
            .diagnostics
            .iter()
            .any(|d| d.code == "PREFLIGHT-MEM-BELOW-GUEST-MIN")
    );
    assert_eq!(res_disabled.readiness, LaunchReadiness::ReadyWithWarnings);
}

/// 11. RecoveryMutation::AttachWin11AssistMedia mutates ONLY win11_assist (preserves tpm_enabled & secure_boot).
#[test]
fn h11_attach_win11_assist_recovery_mutation_is_single_variable() {
    let mut baseline = win11_spec();
    baseline.security.tpm_enabled = true;
    baseline.security.secure_boot = true;
    baseline.security.win11_assist = AssistMediaPolicy::Auto;

    let mutated = apply_mutation(&baseline, &RecoveryMutation::AttachWin11AssistMedia)
        .expect("Auto -> ForceEnable must produce a mutated spec");
    assert_eq!(
        mutated.security.win11_assist,
        AssistMediaPolicy::ForceEnable
    );
    assert!(mutated.security.tpm_enabled);
    assert!(mutated.security.secure_boot);

    // Calling again when already ForceEnable is a no-op (None)
    assert!(apply_mutation(&mutated, &RecoveryMutation::AttachWin11AssistMedia).is_none());
}

/// 12. LaunchReadiness cleanly distinguishes Ready, ReadyWithWarnings, ReadyWithAdaptations, and Blocked.
#[test]
fn h12_launch_readiness_distinguishes_all_four_states() {
    let engine = DefaultCompatEngine::new();
    let host = host_linux_kvm();
    let qemu = full_qemu_x86();

    // Ready: clean LinuxModern with KVM + UEFI + 2 GiB RAM
    let clean = linux_spec();
    let res_ready = engine.resolve(&CompatRequest {
        host: &host,
        qemu: &qemu,
        spec: &clean,
        iso_facts: None,
        policy: PolicyMode::Automatic,
    });
    assert_eq!(res_ready.readiness, LaunchReadiness::Ready);

    // ReadyWithWarnings: LinuxModern with RAM below 1024 MiB guest min (Warning only, no Adaptation)
    let mut warn_spec = linux_spec();
    warn_spec.memory_mib = 512;
    let res_warn = engine.resolve(&CompatRequest {
        host: &host,
        qemu: &qemu,
        spec: &warn_spec,
        iso_facts: None,
        policy: PolicyMode::Automatic,
    });
    assert_eq!(res_warn.readiness, LaunchReadiness::ReadyWithWarnings);

    // ReadyWithAdaptations: Display fallback to SDL (Adaptation)
    let mut qemu_sdl = full_qemu_x86();
    qemu_sdl.displays = DisplayBits::SDL;
    let res_adapt = engine.resolve(&CompatRequest {
        host: &host,
        qemu: &qemu_sdl,
        spec: &clean,
        iso_facts: None,
        policy: PolicyMode::Automatic,
    });
    assert_eq!(res_adapt.readiness, LaunchReadiness::ReadyWithAdaptations);
    assert_eq!(res_adapt.plan.devices.display_backend, DisplayBackend::Sdl);

    // Blocked: RAM exceeds host total
    let mut block_spec = linux_spec();
    block_spec.memory_mib = 65536;
    let res_blocked = engine.resolve(&CompatRequest {
        host: &host,
        qemu: &qemu,
        spec: &block_spec,
        iso_facts: None,
        policy: PolicyMode::Automatic,
    });
    assert_eq!(res_blocked.readiness, LaunchReadiness::Blocked);
}

/// 13. ARM64 Windows 11 with assist ISO and missing qemu-xhci blocks even in Automatic policy.
#[test]
fn h13_arm64_win11_assist_without_usb_controller_blocks() {
    let engine = DefaultCompatEngine::new();
    let mut host = host_linux_kvm();
    host.arch = Architecture::Aarch64;

    let mut qemu = full_qemu_x86();
    qemu.target_arch = Architecture::Aarch64;
    qemu.machines = ["virt".to_string()].into_iter().collect();
    qemu.devices = DeviceBits::VIRTIO_GPU_PCI.union(DeviceBits::VIRTIO_NET_PCI);
    qemu.tpm_backends = TpmBackendBits::EMPTY;
    qemu.swtpm = None;

    let mut spec = win11_spec();
    spec.architecture = Architecture::Aarch64;
    spec.security.win11_assist = AssistMediaPolicy::ForceEnable;

    let res = engine.resolve(&CompatRequest {
        host: &host,
        qemu: &qemu,
        spec: &spec,
        iso_facts: None,
        policy: PolicyMode::Automatic,
    });

    assert_eq!(res.readiness, LaunchReadiness::Blocked);
    assert!(res.diagnostics.iter().any(|d| {
        d.code == "COMPAT-DEV-USB-MISSING-FOR-ASSIST" && d.severity == DiagnosticSeverity::Blocker
    }));
}

/// 14. Win11 already configured with UEFI + tpm_enabled=false + secure_boot=false + Win11 assist enabled
///     on a Windows/WHPX host without swtpm/SMM must NOT be Blocked in PolicyMode::Strict.
#[test]
fn h14_win11_strict_mode_with_assist_and_disabled_secboot_tpm_is_not_blocked_on_whpx() {
    let engine = DefaultCompatEngine::new();
    let host = host_windows_whpx();
    let mut qemu = full_qemu_x86();
    qemu.tpm_backends = TpmBackendBits::EMPTY;
    qemu.swtpm = None;

    let mut spec = win11_spec();
    spec.firmware = FirmwareMode::Uefi;
    spec.security.tpm_enabled = false;
    spec.security.secure_boot = false;
    spec.security.win11_assist = AssistMediaPolicy::Auto;

    let res_strict = engine.resolve(&CompatRequest {
        host: &host,
        qemu: &qemu,
        spec: &spec,
        iso_facts: None,
        policy: PolicyMode::Strict,
    });
    assert_ne!(
        res_strict.readiness,
        LaunchReadiness::Blocked,
        "Win11 with UEFI + disabled TPM/SecureBoot + assist enabled should not block in Strict mode on WHPX: {:?}",
        res_strict.diagnostics
    );
    assert_eq!(res_strict.readiness, LaunchReadiness::ReadyWithAdaptations);
    assert!(
        res_strict.plan.auxiliary_media.iter().any(|m| matches!(
            m,
            AuxMediaPlan::Win11UnattendIso {
                bypass_tpm: true,
                bypass_secboot: true,
                ..
            }
        )),
        "Win11 assist ISO must still be attached"
    );

    // If the user explicitly pins tpm_enabled=true or disables win11_assist, Strict mode MUST still block.
    let mut pinned_tpm = spec.clone();
    pinned_tpm.security.tpm_enabled = true;
    let res_pinned_tpm = engine.resolve(&CompatRequest {
        host: &host,
        qemu: &qemu,
        spec: &pinned_tpm,
        iso_facts: None,
        policy: PolicyMode::Strict,
    });
    assert_eq!(res_pinned_tpm.readiness, LaunchReadiness::Blocked);

    let mut assist_disabled = spec;
    assist_disabled.security.win11_assist = AssistMediaPolicy::Disable;
    let res_assist_disabled = engine.resolve(&CompatRequest {
        host: &host,
        qemu: &qemu,
        spec: &assist_disabled,
        iso_facts: None,
        policy: PolicyMode::Strict,
    });
    assert_eq!(res_assist_disabled.readiness, LaunchReadiness::Blocked);
}

#[test]
fn clipboard_vdagent_gating_and_non_blocking_preflight_info() {
    let engine = DefaultCompatEngine::new();
    let host = host_linux_kvm();
    let mut qemu = full_qemu_x86();
    qemu.devices.insert(DeviceBits::VIRTIO_SERIAL_PCI);
    qemu.has_chardev_qemu_vdagent = true;

    let mut spec = linux_spec();
    spec.clipboard_sharing = true;

    // 1. Enabled + chardev present + virtio-serial-pci supported -> active, no missing warning.
    let res_on = engine.resolve(&CompatRequest {
        host: &host,
        qemu: &qemu,
        spec: &spec,
        iso_facts: None,
        policy: PolicyMode::Automatic,
    });
    assert!(res_on.plan.devices.clipboard_vdagent);
    assert!(
        !res_on
            .diagnostics
            .iter()
            .any(|d| d.code == "PREFLIGHT-CLIPBOARD-VDAGENT-MISSING")
    );

    // 2. Enabled + qemu-vdagent missing -> disabled, non-blocking Info preflight diagnostic.
    let mut qemu_no_vdagent = qemu.clone();
    qemu_no_vdagent.has_chardev_qemu_vdagent = false;
    let res_missing = engine.resolve(&CompatRequest {
        host: &host,
        qemu: &qemu_no_vdagent,
        spec: &spec,
        iso_facts: None,
        policy: PolicyMode::Automatic,
    });
    assert!(!res_missing.plan.devices.clipboard_vdagent);
    assert_eq!(res_missing.readiness, LaunchReadiness::Ready);
    let diag = res_missing
        .diagnostics
        .iter()
        .find(|d| d.code == "PREFLIGHT-CLIPBOARD-VDAGENT-MISSING")
        .expect("missing qemu-vdagent must emit Info preflight diagnostic");
    assert_eq!(diag.severity, DiagnosticSeverity::Info);

    // 3. Enabled + qemu-vdagent present + virtio-serial-pci missing -> disabled.
    let mut qemu_no_serial = full_qemu_x86();
    qemu_no_serial.has_chardev_qemu_vdagent = true;
    let res_no_serial = engine.resolve(&CompatRequest {
        host: &host,
        qemu: &qemu_no_serial,
        spec: &spec,
        iso_facts: None,
        policy: PolicyMode::Automatic,
    });
    assert!(!res_no_serial.plan.devices.clipboard_vdagent);

    // 4. Disabled in VM spec -> disabled even when QEMU supports everything.
    spec.clipboard_sharing = false;
    let res_off = engine.resolve(&CompatRequest {
        host: &host,
        qemu: &qemu,
        spec: &spec,
        iso_facts: None,
        policy: PolicyMode::Automatic,
    });
    assert!(!res_off.plan.devices.clipboard_vdagent);
    assert!(
        !res_off
            .diagnostics
            .iter()
            .any(|d| d.code == "PREFLIGHT-CLIPBOARD-VDAGENT-MISSING")
    );
}
