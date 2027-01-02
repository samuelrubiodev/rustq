use std::collections::BTreeSet;
use std::path::PathBuf;
use std::time::Instant;

use rustq_compat::facts::{
    AccelBits, AcceleratorAvailability, AcceleratorProbe, BinaryFingerprint, CpuFeatureBits,
    CpuTopology, CpuVendor, DeviceBits, DisplayBits, FirmwareArtifact, FirmwareDeliveryBits,
    FirmwareMetaSource, HostCpuFacts, HostFacts, HostMemoryFacts, HostOsInfo, IsaLevel,
    KvmAccessState, ProbeCompleteness, QemuFacts, SemVer, SwtpmFacts, TpmBackendBits, TriState,
};
use rustq_compat::kb::schema::ConfidenceTier;
use rustq_compat::{
    AuxMediaPlan, CompatEngine, CompatRequest, DefaultCompatEngine, DiagnosticSeverity,
    DisplayBackend, FirmwarePlan, KbError, KbRegistry, LaunchReadiness, PolicyMode,
    RejectionReason, TpmPlan,
};
use rustq_core::{
    AcceleratorKind, Architecture, BootOrder, CpuModelPreset, DiskFormat, FirmwareMode,
    GuestOsProfile, NetworkConfig, QemuTuningConfig, Resolution, SecurityConfig, TpmModel, VmSpec,
    WhpxIrqchipMode,
};

fn base_win11_vm() -> VmSpec {
    VmSpec {
        id: "vm-win11".to_string(),
        name: "Windows 11".to_string(),
        architecture: Architecture::X86_64,
        accelerator: AcceleratorKind::Auto,
        cpu_cores: 4,
        memory_mib: 4096,
        disk_path: PathBuf::from("disk.qcow2"),
        disk_format: DiskFormat::Qcow2,
        extra_disks: Vec::new(),
        iso_path: Some(PathBuf::from("win11.iso")),
        firmware: FirmwareMode::Uefi,
        boot_order: BootOrder::DiskThenIso,
        network: NetworkConfig::default(),
        qemu_tuning: QemuTuningConfig {
            cpu_model: CpuModelPreset::Auto,
            whpx_irqchip: WhpxIrqchipMode::Auto,
            hyperv_enlightenments: true,
            extra_args: Vec::new(),
        },
        security: SecurityConfig {
            secure_boot: true,
            tpm_enabled: true,
            tpm_model: TpmModel::Crb,
            ..Default::default()
        },
        guest_os: GuestOsProfile::Windows11,
        guest_resolution: Resolution::new(1920, 1080),
        auto_guest_resolution: true,
        clipboard_sharing: true,
        disk_size_gib: 64,
    }
}

fn host_win11_intel_hybrid_v3() -> HostFacts {
    HostFacts {
        os: HostOsInfo::Windows {
            build: Some(26100),
            whpx_enabled: TriState::Yes,
        },
        arch: Architecture::X86_64,
        cpu: HostCpuFacts {
            vendor: CpuVendor::Intel,
            topology: CpuTopology::Hybrid {
                logical_cpus: 20,
                p_cores: Some(6),
                e_cores: Some(8),
            },
            isa_level: IsaLevel::X86V3,
            features: CpuFeatureBits::SSE4_2
                .union(CpuFeatureBits::POPCNT)
                .union(CpuFeatureBits::AVX)
                .union(CpuFeatureBits::AVX2),
            logical_cpus: 20,
            brand_string: Some("13th Gen Intel Core".to_string()),
        },
        memory: HostMemoryFacts {
            total_mib: Some(16384),
            available_mib: Some(12288),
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

fn qemu_win11_portable_no_tpm() -> QemuFacts {
    let mut machines = BTreeSet::new();
    machines.insert("q35".to_string());
    machines.insert("pc".to_string());

    let mut cpu_models = BTreeSet::new();
    for m in [
        "host",
        "max",
        "Skylake-Client",
        "Broadwell",
        "Haswell",
        "Westmere",
        "Nehalem",
        "qemu64",
    ] {
        cpu_models.insert(m.to_string());
    }

    QemuFacts {
        fingerprint: BinaryFingerprint {
            path: PathBuf::from("qemu-system-x86_64.exe"),
            size_bytes: 20_000_000,
            mtime_unix_secs: 1_700_000_000,
        },
        version: SemVer::new(11, 1, 0),
        target_arch: Architecture::X86_64,
        completeness: ProbeCompleteness::Complete,
        accelerators: AccelBits::WHPX.union(AccelBits::TCG),
        machines,
        cpu_models,
        devices: DeviceBits::VIRTIO_VGA
            .union(DeviceBits::VIRTIO_NET_PCI)
            .union(DeviceBits::E1000)
            .union(DeviceBits::QEMU_XHCI)
            .union(DeviceBits::USB_TABLET)
            .union(DeviceBits::USB_KBD)
            .union(DeviceBits::CFI_PFLASH01),
        tpm_backends: TpmBackendBits::EMPTY,
        displays: DisplayBits::GTK
            .union(DisplayBits::SDL)
            .union(DisplayBits::NONE),
        firmwares: vec![
            FirmwareArtifact {
                id: "edk2-secure".to_string(),
                arch: Architecture::X86_64,
                code_path: PathBuf::from("/qemu/share/edk2-x86_64-secure-code.fd"),
                vars_template_path: Some(PathBuf::from("/qemu/share/edk2-i386-secure-vars.fd")),
                secure_boot: true,
                requires_smm: true,
                enrolled_ms_keys: true,
                delivery_modes: FirmwareDeliveryBits::SPLIT_PFLASH
                    .union(FirmwareDeliveryBits::COMBINED_BIOS),
                metadata_source: FirmwareMetaSource::QemuJsonDescriptor,
            },
            FirmwareArtifact {
                id: "edk2-std".to_string(),
                arch: Architecture::X86_64,
                code_path: PathBuf::from("/qemu/share/edk2-x86_64-code.fd"),
                vars_template_path: Some(PathBuf::from("/qemu/share/edk2-i386-vars.fd")),
                secure_boot: false,
                requires_smm: false,
                enrolled_ms_keys: false,
                delivery_modes: FirmwareDeliveryBits::SPLIT_PFLASH
                    .union(FirmwareDeliveryBits::COMBINED_BIOS),
                metadata_source: FirmwareMetaSource::QemuJsonDescriptor,
            },
        ],
        swtpm: None,
        has_chardev_qemu_vdagent: false,
    }
}

#[test]
fn v1_win11_intel_hybrid_whpx_no_tpm() {
    let engine = DefaultCompatEngine::new();
    let host = host_win11_intel_hybrid_v3();
    let qemu = qemu_win11_portable_no_tpm();
    let spec = base_win11_vm();

    let res = engine.resolve(&CompatRequest {
        host: &host,
        qemu: &qemu,
        spec: &spec,
        iso_facts: None,
        policy: PolicyMode::Automatic,
    });

    assert_eq!(res.readiness, LaunchReadiness::ReadyWithAdaptations);
    assert_eq!(res.plan.accelerator, AcceleratorKind::Whpx);
    assert!(!res.plan.whpx_irqchip_off);
    assert_eq!(res.plan.machine.name, "q35");
    assert!(!res.plan.machine.smm);
    assert!(!res.plan.machine.disable_s3);

    match &res.plan.firmware {
        FirmwarePlan::CombinedBios {
            firmware_id,
            secure,
            ..
        } => {
            assert_eq!(firmware_id, "edk2-std");
            assert!(!secure);
        }
        other => panic!("expected CombinedBios(edk2-std), got {other:?}"),
    }

    let fw_axis = res
        .trace
        .axes
        .iter()
        .find(|a| a.axis == "firmware")
        .expect("firmware axis");
    assert!(fw_axis.rejected.iter().any(|r| {
        r.id == "edk2-secure"
            && r.reasons
                .iter()
                .any(|reason| matches!(reason, RejectionReason::AcceleratorLacksSmm { .. }))
    }));

    assert_eq!(res.plan.tpm, TpmPlan::Disabled);
    let tpm_axis = res
        .trace
        .axes
        .iter()
        .find(|a| a.axis == "tpm")
        .expect("tpm axis");
    assert!(tpm_axis.rejected.iter().any(|r| {
        r.id == "native_tpm2"
            && r.reasons
                .iter()
                .any(|reason| matches!(reason, RejectionReason::QemuMissingTpmEmulator { .. }))
    }));

    assert!(
        res.plan
            .auxiliary_media
            .contains(&AuxMediaPlan::Win11UnattendIso {
                bypass_tpm: true,
                bypass_secboot: true,
                bypass_ram: false,
                bypass_cpu: true,
            })
    );

    assert_eq!(res.plan.cpu.model, "Westmere");
    assert_eq!(
        res.plan.cpu.to_qemu_arg(),
        "Westmere,-arat,-svm,-tsc-deadline,-vmx,hv_relaxed,hv_vapic,hv_spinlocks=0x1fff"
    );

    assert!(
        res.diagnostics
            .iter()
            .any(|d| d.code == "KB-001" && d.confidence == ConfidenceTier::Confirmed)
    );
    assert!(
        res.diagnostics
            .iter()
            .any(|d| d.code == "KB-002" && d.confidence == ConfidenceTier::Confirmed)
    );
}

#[test]
fn v2_future_proof_custom_ovmf_whpx_nosmm_selected_without_code_change() {
    let engine = DefaultCompatEngine::new();
    let host = host_win11_intel_hybrid_v3();
    let mut qemu = qemu_win11_portable_no_tpm();
    qemu.firmwares.push(FirmwareArtifact {
        id: "ovmf-whpx-secboot-nosmm".to_string(),
        arch: Architecture::X86_64,
        code_path: PathBuf::from("/qemu/share/ovmf-whpx-secboot-nosmm.fd"),
        vars_template_path: None,
        secure_boot: true,
        requires_smm: false,
        enrolled_ms_keys: true,
        delivery_modes: FirmwareDeliveryBits::COMBINED_BIOS,
        metadata_source: FirmwareMetaSource::QemuJsonDescriptor,
    });
    let spec = base_win11_vm();

    let res = engine.resolve(&CompatRequest {
        host: &host,
        qemu: &qemu,
        spec: &spec,
        iso_facts: None,
        policy: PolicyMode::Automatic,
    });

    match &res.plan.firmware {
        FirmwarePlan::CombinedBios {
            firmware_id,
            secure,
            ..
        } => {
            assert_eq!(firmware_id, "ovmf-whpx-secboot-nosmm");
            assert!(*secure);
        }
        other => panic!("expected CombinedBios(ovmf-whpx-secboot-nosmm), got {other:?}"),
    }
    assert!(!res.plan.machine.smm);
    assert!(
        !res.diagnostics.iter().any(|d| d.code == "KB-001"),
        "KB-001 must not emit a warning when a non-SMM Secure Boot firmware succeeds"
    );
    assert!(
        res.plan
            .auxiliary_media
            .contains(&AuxMediaPlan::Win11UnattendIso {
                bypass_tpm: true,
                bypass_secboot: false,
                bypass_ram: false,
                bypass_cpu: true,
            })
    );

    // When TPM emulator + swtpm are also present alongside non-SMM Secure Boot, readiness must be Ready.
    qemu.tpm_backends = TpmBackendBits::EMULATOR;
    qemu.devices.insert(DeviceBits::TPM_CRB);
    qemu.swtpm = Some(SwtpmFacts {
        binary_path: PathBuf::from("/qemu/swtpm.exe"),
        version: Some(SemVer::new(0, 9, 0)),
    });
    let res_ready = engine.resolve(&CompatRequest {
        host: &host,
        qemu: &qemu,
        spec: &spec,
        iso_facts: None,
        policy: PolicyMode::Automatic,
    });
    assert_eq!(res_ready.readiness, LaunchReadiness::Ready);
    assert!(!res_ready.diagnostics.iter().any(|d| d.code == "KB-001"));
}

#[test]
fn v3_future_proof_windows_qemu_with_tpm_emulator_enables_swtpm_without_code_change() {
    let engine = DefaultCompatEngine::new();
    let host = host_win11_intel_hybrid_v3();
    let mut qemu = qemu_win11_portable_no_tpm();
    qemu.tpm_backends = TpmBackendBits::EMULATOR;
    qemu.devices.insert(DeviceBits::TPM_CRB);
    qemu.swtpm = Some(SwtpmFacts {
        binary_path: PathBuf::from("/qemu/swtpm.exe"),
        version: Some(SemVer::new(0, 9, 0)),
    });
    let spec = base_win11_vm();

    let res = engine.resolve(&CompatRequest {
        host: &host,
        qemu: &qemu,
        spec: &spec,
        iso_facts: None,
        policy: PolicyMode::Automatic,
    });

    assert_eq!(
        res.plan.tpm,
        TpmPlan::SwtpmEmulator {
            device: "tpm-crb".to_string(),
            swtpm_binary: PathBuf::from("/qemu/swtpm.exe"),
        }
    );
    assert!(!res.diagnostics.iter().any(|d| d.code == "KB-002"));
    assert!(
        res.plan
            .auxiliary_media
            .contains(&AuxMediaPlan::Win11UnattendIso {
                bypass_tpm: false,
                bypass_secboot: true,
                bypass_ram: false,
                bypass_cpu: true,
            })
    );
}

#[test]
fn v4_linux_same_intel_hybrid_cpu_uses_kvm_host_smm_split_pflash_and_swtpm() {
    let engine = DefaultCompatEngine::new();
    let mut host = host_win11_intel_hybrid_v3();
    host.os = HostOsInfo::Linux {
        kernel: Some(SemVer::new(6, 12, 0)),
        kvm_access: KvmAccessState::Accessible,
    };
    host.accelerators = vec![
        AcceleratorProbe {
            kind: AcceleratorKind::Kvm,
            availability: AcceleratorAvailability::Available,
        },
        AcceleratorProbe {
            kind: AcceleratorKind::Tcg,
            availability: AcceleratorAvailability::Available,
        },
    ];

    let mut qemu = qemu_win11_portable_no_tpm();
    qemu.version = SemVer::new(9, 2, 0);
    qemu.accelerators = AccelBits::KVM.union(AccelBits::TCG);
    qemu.tpm_backends = TpmBackendBits::EMULATOR;
    qemu.devices.insert(DeviceBits::TPM_CRB);
    qemu.swtpm = Some(SwtpmFacts {
        binary_path: PathBuf::from("/usr/bin/swtpm"),
        version: Some(SemVer::new(0, 9, 0)),
    });

    let spec = base_win11_vm();

    let res = engine.resolve(&CompatRequest {
        host: &host,
        qemu: &qemu,
        spec: &spec,
        iso_facts: None,
        policy: PolicyMode::Automatic,
    });

    assert_eq!(res.readiness, LaunchReadiness::Ready);
    assert_eq!(res.plan.accelerator, AcceleratorKind::Kvm);
    assert_eq!(res.plan.machine.name, "q35");
    assert!(res.plan.machine.smm);
    assert!(res.plan.machine.disable_s3);
    assert!(matches!(
        res.plan.firmware,
        FirmwarePlan::SplitPflash {
            ref firmware_id,
            secure: true,
            ..
        } if firmware_id == "edk2-secure"
    ));
    assert!(matches!(
        res.plan.tpm,
        TpmPlan::SwtpmEmulator { ref device, .. } if device == "tpm-crb"
    ));
    assert_eq!(res.plan.cpu.model, "host");
    assert!(res.plan.cpu.disabled_flags.is_empty());
    assert_eq!(
        res.plan.cpu.to_qemu_arg(),
        "host,hv_relaxed,hv_vapic,hv_spinlocks=0x1fff"
    );
    assert!(
        !res.trace
            .matched_rules
            .iter()
            .any(|r| r == "KB-001" || r == "KB-002" || r == "KB-003")
    );
}

#[test]
fn v5_hypothesis_guardrail_and_strict_vs_automatic_pinned_qemu64() {
    let host = host_win11_intel_hybrid_v3();
    let qemu = qemu_win11_portable_no_tpm();
    let spec = base_win11_vm();

    // (a) Hypothesis rule penalizing Westmere by 100 MUST NOT change winner or rank.
    let hyp_layer = KbRegistry::from_toml(
        r#"
schema_version = 1

[[rules]]
id = "HYP-999"
confidence = "hypothesis"
description = "Unverified hypothesis against Westmere"

[rules.when]
accelerator = "whpx"

[[rules.effects]]
type = "penalize_cpu_models"
models = ["Westmere"]
penalty = 100
reason_key = "hyp.westmere"
"#,
    )
    .expect("valid hypothesis layer");

    let merged = KbRegistry::merge_layers(&[KbRegistry::embedded(), hyp_layer]);
    let engine_hyp = DefaultCompatEngine::with_kb(merged);
    let res_hyp = engine_hyp.resolve(&CompatRequest {
        host: &host,
        qemu: &qemu,
        spec: &spec,
        iso_facts: None,
        policy: PolicyMode::Automatic,
    });
    assert_eq!(res_hyp.plan.cpu.model, "Westmere");
    assert!(res_hyp.trace.notes.iter().any(|n| n.contains("HYP-999")));

    // (b) Pinned Qemu64 on Windows11: Strict => Blocked with BelowGuestMinIsa; Automatic => Westmere + Adaptation
    let engine = DefaultCompatEngine::new();
    let mut pinned_spec = spec.clone();
    pinned_spec.qemu_tuning.cpu_model = CpuModelPreset::Qemu64;

    let res_strict = engine.resolve(&CompatRequest {
        host: &host,
        qemu: &qemu,
        spec: &pinned_spec,
        iso_facts: None,
        policy: PolicyMode::Strict,
    });
    assert_eq!(res_strict.readiness, LaunchReadiness::Blocked);
    let cpu_axis = res_strict
        .trace
        .axes
        .iter()
        .find(|a| a.axis == "cpu")
        .expect("cpu axis");
    assert!(cpu_axis.rejected.iter().any(|r| {
        r.id == "qemu64"
            && r.reasons.contains(&RejectionReason::BelowGuestMinIsa {
                required: IsaLevel::X86V2,
                actual: IsaLevel::X86V1,
            })
    }));

    let res_auto = engine.resolve(&CompatRequest {
        host: &host,
        qemu: &qemu,
        spec: &pinned_spec,
        iso_facts: None,
        policy: PolicyMode::Automatic,
    });
    assert_eq!(res_auto.plan.cpu.model, "Westmere");
    assert!(res_auto.diagnostics.iter().any(|d| {
        d.code == "COMPAT-CPU-PINNED-REJECTED" && d.severity == DiagnosticSeverity::Adaptation
    }));
}

#[test]
fn v6_solver_latency_and_determinism() {
    let engine = DefaultCompatEngine::new();
    let host = host_win11_intel_hybrid_v3();
    let qemu = qemu_win11_portable_no_tpm();
    let spec = base_win11_vm();
    let req = CompatRequest {
        host: &host,
        qemu: &qemu,
        spec: &spec,
        iso_facts: None,
        policy: PolicyMode::Automatic,
    };

    let baseline = engine.resolve(&req);
    for _ in 0..100 {
        let next = engine.resolve(&req);
        assert_eq!(next.plan, baseline.plan);
        assert_eq!(next.plan.cpu.to_qemu_arg(), baseline.plan.cpu.to_qemu_arg());
    }

    let start = Instant::now();
    for _ in 0..1000 {
        let _ = std::hint::black_box(engine.resolve(&req));
    }
    let avg_us = start.elapsed().as_micros() as f64 / 1000.0;
    assert!(
        avg_us < 200.0,
        "average resolve() latency {avg_us:.2} us exceeded 200 us budget"
    );
}

#[test]
fn v7_intel_uniform_x86v2_host_enforces_isa_ceiling() {
    let engine = DefaultCompatEngine::new();
    let mut host = host_win11_intel_hybrid_v3();
    host.cpu.topology = CpuTopology::Uniform {
        logical_cpus: 8,
        physical_cores: Some(4),
    };
    host.cpu.isa_level = IsaLevel::X86V2;

    let qemu = qemu_win11_portable_no_tpm();
    let spec = base_win11_vm();

    let res = engine.resolve(&CompatRequest {
        host: &host,
        qemu: &qemu,
        spec: &spec,
        iso_facts: None,
        policy: PolicyMode::Automatic,
    });

    assert_eq!(res.plan.cpu.model, "Westmere");
    let cpu_axis = res
        .trace
        .axes
        .iter()
        .find(|a| a.axis == "cpu")
        .expect("cpu axis");
    for model in ["Skylake-Client", "Broadwell", "Haswell"] {
        assert!(cpu_axis.rejected.iter().any(|r| {
            r.id == model
                && r.reasons.contains(&RejectionReason::ExceedsHostIsaCeiling {
                    model_isa: IsaLevel::X86V3,
                    host_isa: IsaLevel::X86V2,
                })
        }));
    }
}

#[test]
fn v8_amd_uniform_x86v3_whpx_selects_haswell_and_strips_tsx() {
    let engine = DefaultCompatEngine::new();
    let mut host = host_win11_intel_hybrid_v3();
    host.cpu.vendor = CpuVendor::Amd;
    host.cpu.topology = CpuTopology::Uniform {
        logical_cpus: 16,
        physical_cores: Some(8),
    };
    host.cpu.isa_level = IsaLevel::X86V3;

    let qemu = qemu_win11_portable_no_tpm();
    let spec = base_win11_vm();

    let res = engine.resolve(&CompatRequest {
        host: &host,
        qemu: &qemu,
        spec: &spec,
        iso_facts: None,
        policy: PolicyMode::Automatic,
    });

    assert_eq!(res.plan.cpu.model, "Haswell");
    assert_eq!(
        res.plan.cpu.to_qemu_arg(),
        "Haswell,-arat,-hle,-rtm,-svm,-tsc-deadline,-vmx,hv_relaxed,hv_vapic,hv_spinlocks=0x1fff"
    );
}

#[test]
fn v9_macos_apple_silicon_native_hvf_and_cross_arch_tcg() {
    let engine = DefaultCompatEngine::new();
    let host = HostFacts {
        os: HostOsInfo::MacOs {
            version: Some(SemVer::new(15, 2, 0)),
            hvf_supported: TriState::Yes,
        },
        arch: Architecture::Aarch64,
        cpu: HostCpuFacts {
            vendor: CpuVendor::Apple,
            topology: CpuTopology::Hybrid {
                logical_cpus: 10,
                p_cores: Some(6),
                e_cores: Some(4),
            },
            isa_level: IsaLevel::Arm64V8,
            features: CpuFeatureBits::EMPTY,
            logical_cpus: 10,
            brand_string: Some("Apple M3 Pro".to_string()),
        },
        memory: HostMemoryFacts {
            total_mib: Some(18432),
            available_mib: Some(12000),
        },
        accelerators: vec![
            AcceleratorProbe {
                kind: AcceleratorKind::Hvf,
                availability: AcceleratorAvailability::Available,
            },
            AcceleratorProbe {
                kind: AcceleratorKind::Tcg,
                availability: AcceleratorAvailability::Available,
            },
        ],
    };

    let mut machines = BTreeSet::new();
    machines.insert("virt".to_string());
    let mut cpu_models = BTreeSet::new();
    cpu_models.insert("host".to_string());
    cpu_models.insert("max".to_string());
    cpu_models.insert("cortex-a72".to_string());

    let qemu_arm = QemuFacts {
        fingerprint: BinaryFingerprint {
            path: PathBuf::from("/opt/homebrew/bin/qemu-system-aarch64"),
            size_bytes: 15_000_000,
            mtime_unix_secs: 1_700_000_000,
        },
        version: SemVer::new(9, 2, 0),
        target_arch: Architecture::Aarch64,
        completeness: ProbeCompleteness::Complete,
        accelerators: AccelBits::HVF.union(AccelBits::TCG),
        machines,
        cpu_models,
        devices: DeviceBits::VIRTIO_GPU_PCI
            .union(DeviceBits::VIRTIO_NET_PCI)
            .union(DeviceBits::TPM_TIS_DEVICE)
            .union(DeviceBits::QEMU_XHCI),
        tpm_backends: TpmBackendBits::EMULATOR,
        displays: DisplayBits::COCOA.union(DisplayBits::NONE),
        firmwares: vec![FirmwareArtifact {
            id: "edk2-aarch64".to_string(),
            arch: Architecture::Aarch64,
            code_path: PathBuf::from("/opt/homebrew/share/qemu/edk2-aarch64-code.fd"),
            vars_template_path: Some(PathBuf::from("/opt/homebrew/share/qemu/edk2-arm-vars.fd")),
            secure_boot: false,
            requires_smm: false,
            enrolled_ms_keys: false,
            delivery_modes: FirmwareDeliveryBits::SPLIT_PFLASH,
            metadata_source: FirmwareMetaSource::QemuJsonDescriptor,
        }],
        swtpm: Some(SwtpmFacts {
            binary_path: PathBuf::from("/opt/homebrew/bin/swtpm"),
            version: Some(SemVer::new(0, 9, 0)),
        }),
        has_chardev_qemu_vdagent: false,
    };

    let mut arm_vm = base_win11_vm();
    arm_vm.architecture = Architecture::Aarch64;
    arm_vm.guest_os = GuestOsProfile::LinuxModern;
    arm_vm.security.secure_boot = false;
    arm_vm.security.tpm_enabled = true;

    let res_arm = engine.resolve(&CompatRequest {
        host: &host,
        qemu: &qemu_arm,
        spec: &arm_vm,
        iso_facts: None,
        policy: PolicyMode::Automatic,
    });

    assert_eq!(res_arm.plan.accelerator, AcceleratorKind::Hvf);
    assert_eq!(res_arm.plan.machine.name, "virt");
    assert_eq!(res_arm.plan.cpu.model, "host");
    assert_eq!(res_arm.plan.devices.gpu_device, "virtio-gpu-pci");
    assert_eq!(res_arm.plan.devices.display_backend, DisplayBackend::Cocoa);
    assert!(!res_arm.plan.devices.zoom_to_fit);
    assert!(matches!(
        res_arm.plan.tpm,
        TpmPlan::SwtpmEmulator { ref device, .. } if device == "tpm-tis-device"
    ));

    // Cross-arch X86_64 VM on Apple Silicon host
    let mut qemu_x86 = qemu_win11_portable_no_tpm();
    qemu_x86.accelerators = AccelBits::HVF.union(AccelBits::TCG);
    let mut x86_vm = base_win11_vm();
    x86_vm.guest_os = GuestOsProfile::LinuxModern;
    x86_vm.security.secure_boot = false;
    x86_vm.security.tpm_enabled = false;

    let res_cross = engine.resolve(&CompatRequest {
        host: &host,
        qemu: &qemu_x86,
        spec: &x86_vm,
        iso_facts: None,
        policy: PolicyMode::Automatic,
    });

    assert_eq!(res_cross.plan.accelerator, AcceleratorKind::Tcg);
    let accel_axis = res_cross
        .trace
        .axes
        .iter()
        .find(|a| a.axis == "accelerator")
        .expect("accelerator axis");
    assert!(accel_axis.rejected.iter().any(|r| {
        r.id == "hvf"
            && r.reasons
                .contains(&RejectionReason::CrossArchRequiresEmulation)
    }));
    assert!(
        res_cross
            .diagnostics
            .iter()
            .any(|d| d.code == "COMPAT-CROSS-ARCH-TCG")
    );
}

#[test]
fn kb_static_validation_rejects_malformed_documents() {
    assert!(matches!(
        KbRegistry::from_toml("schema_version = 2\nrules = []\n"),
        Err(KbError::UnsupportedSchemaVersion {
            found: 2,
            expected: 1
        })
    ));

    assert!(matches!(
        KbRegistry::from_toml(
            r#"
schema_version = 1
[[rules]]
id = ""
confidence = "confirmed"
[rules.when]
accelerator = "whpx"
[[rules.effects]]
type = "penalize_cpu_models"
models = ["max"]
penalty = 10
reason_key = "r"
"#
        ),
        Err(KbError::EmptyRuleId)
    ));

    assert!(matches!(
        KbRegistry::from_toml(
            r#"
schema_version = 1
[[rules]]
id = "DUP-1"
confidence = "confirmed"
[rules.when]
accelerator = "whpx"
[[rules.effects]]
type = "penalize_cpu_models"
models = ["max"]
penalty = 10
reason_key = "r"

[[rules]]
id = "DUP-1"
confidence = "confirmed"
[rules.when]
accelerator = "whpx"
[[rules.effects]]
type = "penalize_cpu_models"
models = ["max"]
penalty = 5
reason_key = "r"
"#
        ),
        Err(KbError::DuplicateRuleId(_))
    ));

    assert!(matches!(
        KbRegistry::from_toml(
            r#"
schema_version = 1
[[rules]]
id = "BAD-PENALTY"
confidence = "confirmed"
[rules.when]
accelerator = "whpx"
[[rules.effects]]
type = "penalize_cpu_models"
models = ["max"]
penalty = 0
reason_key = "r"
"#
        ),
        Err(KbError::NonPositiveWeight { value: 0, .. })
    ));

    assert!(matches!(
        KbRegistry::from_toml(
            r#"
schema_version = 1
[[rules]]
id = "BAD-VER"
confidence = "confirmed"
[rules.when]
qemu_version_gte = "not-a-version"
[[rules.effects]]
type = "penalize_cpu_models"
models = ["max"]
penalty = 5
reason_key = "r"
"#
        ),
        Err(KbError::InvalidSemVer { .. })
    ));
}

#[test]
fn vm_toml_without_guest_os_defaults_to_generic() {
    let legacy_toml = r#"
id = "legacy-vm"
name = "Legacy VM"
architecture = "x86_64"
accelerator = "auto"
cpu_cores = 2
memory_mib = 2048
disk_path = "disk.qcow2"
disk_format = "qcow2"
disk_size_gib = 20

[guest_resolution]
width = 1280
height = 720
"#;
    let parsed: VmSpec = toml::from_str(legacy_toml).expect("legacy vm.toml must deserialize");
    assert_eq!(parsed.guest_os, GuestOsProfile::Generic);
}

#[test]
fn tcg_on_x86v1_host_accepts_max_cpu_for_win11() {
    let engine = DefaultCompatEngine::new();
    let mut host = host_win11_intel_hybrid_v3();
    host.cpu.topology = CpuTopology::Uniform {
        logical_cpus: 4,
        physical_cores: Some(4),
    };
    host.cpu.isa_level = IsaLevel::X86V1;
    host.accelerators = vec![AcceleratorProbe {
        kind: AcceleratorKind::Tcg,
        availability: AcceleratorAvailability::Available,
    }];

    let mut qemu = qemu_win11_portable_no_tpm();
    qemu.accelerators = AccelBits::TCG;

    let mut spec = base_win11_vm();
    spec.accelerator = AcceleratorKind::Tcg;

    let res = engine.resolve(&CompatRequest {
        host: &host,
        qemu: &qemu,
        spec: &spec,
        iso_facts: None,
        policy: PolicyMode::Automatic,
    });

    assert_eq!(res.plan.accelerator, AcceleratorKind::Tcg);
    assert_eq!(res.plan.cpu.model, "max");
}

#[test]
fn tpm_model_preference_and_macos_fallback_display() {
    let engine = DefaultCompatEngine::new();
    let mut host = host_win11_intel_hybrid_v3();
    host.os = HostOsInfo::MacOs {
        version: Some(SemVer::new(15, 2, 0)),
        hvf_supported: TriState::Yes,
    };
    host.accelerators = vec![AcceleratorProbe {
        kind: AcceleratorKind::Tcg,
        availability: AcceleratorAvailability::Available,
    }];

    let mut qemu = qemu_win11_portable_no_tpm();
    qemu.completeness = ProbeCompleteness::FallbackOnly;
    qemu.displays = DisplayBits::EMPTY;
    qemu.tpm_backends = TpmBackendBits::EMULATOR;
    qemu.devices.insert(DeviceBits::TPM_CRB);
    qemu.devices.insert(DeviceBits::TPM_TIS);
    qemu.swtpm = Some(SwtpmFacts {
        binary_path: PathBuf::from("/opt/homebrew/bin/swtpm"),
        version: Some(SemVer::new(0, 9, 0)),
    });

    let mut spec = base_win11_vm();
    spec.accelerator = AcceleratorKind::Tcg;
    spec.security.tpm_model = TpmModel::Tis;

    let res = engine.resolve(&CompatRequest {
        host: &host,
        qemu: &qemu,
        spec: &spec,
        iso_facts: None,
        policy: PolicyMode::Automatic,
    });

    assert_eq!(res.plan.devices.display_backend, DisplayBackend::Cocoa);
    assert_eq!(
        res.plan.tpm,
        TpmPlan::SwtpmEmulator {
            device: "tpm-tis".to_string(),
            swtpm_binary: PathBuf::from("/opt/homebrew/bin/swtpm"),
        }
    );
}
