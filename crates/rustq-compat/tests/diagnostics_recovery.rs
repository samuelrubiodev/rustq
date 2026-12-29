use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use rustq_compat::facts::{
    AccelBits, AcceleratorAvailability, AcceleratorProbe, BinaryFingerprint, CpuFeatureBits,
    CpuTopology, CpuVendor, DeviceBits, DisplayBits, FirmwareArtifact, FirmwareDeliveryBits,
    FirmwareMetaSource, HostCpuFacts, HostFacts, HostMemoryFacts, HostOsInfo, IsaLevel,
    ProbeCompleteness, QemuFacts, SemVer, TpmBackendBits, TriState,
};
use rustq_compat::kb::schema::ConfidenceTier;
use rustq_compat::{
    AttemptOutcome, CauseCertainty, CompatActionKind, CompatEngine, CompatRequest,
    CompatResolution, CpuPlan, DecisionTrace, DefaultCompatEngine, DevicePlan, DiagnosticEvidence,
    DisplayBackend, ExecutionSnapshot, FirmwarePlan, KbError, KbRegistry, LaunchPlan,
    LaunchReadiness, MAX_AUTO_ATTEMPTS, MachinePlan, PolicyMode, RecoveryMutation, RecoverySource,
    RtcBase, SafeToggleFlag, TpmPlan, apply_mutation, sanitize_log_line, sanitize_logs_for_issue,
    split_tagged_logs,
};
use rustq_core::{
    AcceleratorKind, Architecture, BootOrder, CpuModelPreset, DiskFormat, ExtraDiskSpec,
    FirmwareMode, GuestOsProfile, NetworkConfig, QemuTuningConfig, Resolution, SecurityConfig,
    TpmModel, VmRunState, VmSpec, WhpxIrqchipMode,
};

fn base_win11_vm() -> VmSpec {
    VmSpec {
        id: "vm-win11".to_string(),
        name: "Windows 11".to_string(),
        architecture: Architecture::X86_64,
        accelerator: AcceleratorKind::Auto,
        cpu_cores: 4,
        memory_mib: 4096,
        disk_path: PathBuf::from(r"C:\Users\alice\VMs\win11\disk.qcow2"),
        disk_format: DiskFormat::Qcow2,
        extra_disks: vec![ExtraDiskSpec {
            path: PathBuf::from(r"C:\Users\alice\VMs\win11\data.qcow2"),
            format: DiskFormat::Qcow2,
            size_gib: 32,
        }],
        iso_path: Some(PathBuf::from("win11.iso")),
        firmware: FirmwareMode::Uefi,
        boot_order: BootOrder::DiskThenIso,
        network: NetworkConfig::default(),
        qemu_tuning: QemuTuningConfig {
            cpu_model: CpuModelPreset::SkylakeClient,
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

fn base_launch_plan(accel: AcceleratorKind, cpu_model: &str, whpx_irqchip_off: bool) -> LaunchPlan {
    LaunchPlan {
        vm_id: "vm-win11".to_string(),
        vm_name: "Windows 11".to_string(),
        architecture: Architecture::X86_64,
        accelerator: accel,
        whpx_irqchip_off,
        machine: MachinePlan {
            name: "q35".to_string(),
            smm: false,
            disable_s3: false,
        },
        cpu: CpuPlan {
            model: cpu_model.to_string(),
            enabled_flags: BTreeSet::from(["hv_relaxed".to_string(), "hv_vapic".to_string()]),
            disabled_flags: BTreeSet::new(),
            properties: BTreeMap::new(),
        },
        firmware: FirmwarePlan::CombinedBios {
            firmware_id: "60-edk2-x86_64".to_string(),
            code_path: PathBuf::from("edk2-x86_64-code.fd"),
            vars_template_path: None,
            secure: false,
        },
        tpm: TpmPlan::Disabled,
        auxiliary_media: Vec::new(),
        devices: DevicePlan {
            gpu_device: "virtio-vga".to_string(),
            display_backend: DisplayBackend::Sdl,
            zoom_to_fit: true,
            guest_resolution: Resolution::new(1920, 1080),
            network: NetworkConfig::default(),
            rtc_base: RtcBase::Localtime,
            usb_controller: true,
            usb_tablet: true,
            usb_kbd: true,
            clipboard_vdagent: false,
        },
        cpu_cores: 4,
        memory_mib: 4096,
        disk_path: PathBuf::from("disk.qcow2"),
        disk_format: DiskFormat::Qcow2,
        extra_disks: Vec::new(),
        iso_path: Some(PathBuf::from("win11.iso")),
        boot_order: BootOrder::DiskThenIso,
        extra_args: Vec::new(),
    }
}

fn host_win11_intel_hybrid() -> HostFacts {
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
            features: CpuFeatureBits::SSE4_2
                .union(CpuFeatureBits::POPCNT)
                .union(CpuFeatureBits::AVX)
                .union(CpuFeatureBits::AVX2),
            logical_cpus: 16,
            brand_string: Some("13th Gen Intel(R) Core(TM) i7-13620H".to_string()),
        },
        memory: HostMemoryFacts {
            total_mib: Some(16384),
            available_mib: Some(8192),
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

fn qemu_win11_standard() -> QemuFacts {
    let mut machines = BTreeSet::new();
    machines.insert("q35".to_string());
    machines.insert("pc".to_string());

    let mut cpu_models = BTreeSet::new();
    for m in [
        "Westmere",
        "Haswell",
        "Skylake-Client",
        "Nehalem",
        "max",
        "qemu64",
    ] {
        cpu_models.insert(m.to_string());
    }

    QemuFacts {
        target_arch: Architecture::X86_64,
        fingerprint: BinaryFingerprint {
            path: PathBuf::from("qemu-system-x86_64.exe"),
            size_bytes: 1024,
            mtime_unix_secs: 1,
        },
        version: SemVer::new(11, 1, 0),
        accelerators: AccelBits::WHPX.union(AccelBits::TCG),
        machines,
        cpu_models,
        devices: DeviceBits::VIRTIO_VGA,
        tpm_backends: TpmBackendBits::EMPTY,
        displays: DisplayBits::SDL.union(DisplayBits::GTK),
        firmwares: vec![
            FirmwareArtifact {
                id: "50-edk2-x86_64-secure".to_string(),
                arch: Architecture::X86_64,
                code_path: PathBuf::from("edk2-x86_64-secure-code.fd"),
                vars_template_path: Some(PathBuf::from("edk2-i386-secure-vars.fd")),
                secure_boot: true,
                requires_smm: true,
                enrolled_ms_keys: false,
                delivery_modes: FirmwareDeliveryBits::SPLIT_PFLASH,
                metadata_source: FirmwareMetaSource::QemuJsonDescriptor,
            },
            FirmwareArtifact {
                id: "60-edk2-x86_64".to_string(),
                arch: Architecture::X86_64,
                code_path: PathBuf::from("edk2-x86_64-code.fd"),
                vars_template_path: None,
                secure_boot: false,
                requires_smm: false,
                enrolled_ms_keys: false,
                delivery_modes: FirmwareDeliveryBits::COMBINED_BIOS,
                metadata_source: FirmwareMetaSource::QemuJsonDescriptor,
            },
        ],
        swtpm: None,
        has_chardev_qemu_vdagent: false,
        completeness: ProbeCompleteness::Complete,
    }
}

/// R1: WHPX partition init failure -> Confirmed KB-006 + SwitchAccelerator(Tcg) + EnableWhpxGuide.
#[test]
fn r1_whpx_init_failure_confirmed() {
    let engine = DefaultCompatEngine::new();
    let plan = base_launch_plan(AcceleratorKind::Whpx, "Westmere", false);
    let snapshot = ExecutionSnapshot {
        plan: &plan,
        exit_code: Some(1),
        elapsed_secs: 1,
        qmp_state: None,
        stderr_lines: vec![
            r"qemu-system-x86_64: whpx: WHvCreatePartition failed (0x80370102)".to_string(),
            "qemu-system-x86_64: failed to initialize whpx: Function not implemented".to_string(),
        ],
        stdout_lines: Vec::new(),
    };

    let report = engine.diagnose(&snapshot);
    assert_eq!(report.overall_certainty, CauseCertainty::Confirmed);
    assert_eq!(report.causes.len(), 1);
    let cause = &report.causes[0];
    assert_eq!(cause.rule_id, "KB-006");
    assert_eq!(cause.certainty, CauseCertainty::Confirmed);
    assert_eq!(
        cause.suggested_action,
        Some(CompatActionKind::EnableWhpxGuide)
    );
    assert_eq!(
        cause.suggested_mutations,
        vec![RecoveryMutation::SwitchAccelerator(AcceleratorKind::Tcg)]
    );
    assert!(
        cause
            .evidence
            .iter()
            .any(|e| matches!(e, DiagnosticEvidence::FatalStderr { .. }))
    );
}

/// R2: TPM backend missing -> Confirmed KB-002 + AttachWin11Assist + AttachWin11AssistMedia.
#[test]
fn r2_tpm_missing_confirmed() {
    let engine = DefaultCompatEngine::new();
    let plan = base_launch_plan(AcceleratorKind::Whpx, "Westmere", false);
    let snapshot = ExecutionSnapshot {
        plan: &plan,
        exit_code: Some(1),
        elapsed_secs: 0,
        qmp_state: None,
        stderr_lines: vec![
            "qemu-system-x86_64: -device tpm-crb,tpmdev=tpm0: Property 'tpm-crb' not found"
                .to_string(),
        ],
        stdout_lines: Vec::new(),
    };

    let report = engine.diagnose(&snapshot);
    assert_eq!(report.overall_certainty, CauseCertainty::Confirmed);
    let kb002 = report
        .causes
        .iter()
        .find(|c| c.rule_id == "KB-002")
        .expect("KB-002 must match");
    assert_eq!(kb002.certainty, CauseCertainty::Confirmed);
    assert_eq!(
        kb002.suggested_action,
        Some(CompatActionKind::AttachWin11Assist)
    );
    assert_eq!(
        kb002.suggested_mutations,
        vec![RecoveryMutation::AttachWin11AssistMedia]
    );
}

/// R3: KVM permission denied -> Confirmed KB-007 + FixKvmPermissionsGuide + SwitchAccelerator(Tcg).
#[test]
fn r3_kvm_permission_denied_confirmed() {
    let engine = DefaultCompatEngine::new();
    let plan = base_launch_plan(AcceleratorKind::Kvm, "host", false);
    let snapshot = ExecutionSnapshot {
        plan: &plan,
        exit_code: Some(1),
        elapsed_secs: 0,
        qmp_state: None,
        stderr_lines: vec![
            "Could not access KVM kernel module: Permission denied".to_string(),
            "qemu-system-x86_64: failed to initialize kvm: Permission denied".to_string(),
        ],
        stdout_lines: Vec::new(),
    };

    let report = engine.diagnose(&snapshot);
    assert_eq!(report.overall_certainty, CauseCertainty::Confirmed);
    assert_eq!(report.causes.len(), 1);
    let cause = &report.causes[0];
    assert_eq!(cause.rule_id, "KB-007");
    assert_eq!(
        cause.suggested_action,
        Some(CompatActionKind::FixKvmPermissionsGuide)
    );
    assert_eq!(
        cause.suggested_mutations,
        vec![RecoveryMutation::SwitchAccelerator(AcceleratorKind::Tcg)]
    );
}

/// R4: WHPX OVMF SMM/pflash failure -> Confirmed KB-001 + FallbackStandardUefi & AttachWin11AssistMedia.
#[test]
fn r4_whpx_smm_pflash_confirmed() {
    let engine = DefaultCompatEngine::new();
    let plan = base_launch_plan(AcceleratorKind::Whpx, "Westmere", false);
    let snapshot = ExecutionSnapshot {
        plan: &plan,
        exit_code: Some(1),
        elapsed_secs: 1,
        qmp_state: None,
        stderr_lines: vec![
            "qemu-system-x86_64: SMM is not supported by the current accelerator".to_string(),
        ],
        stdout_lines: Vec::new(),
    };

    let report = engine.diagnose(&snapshot);
    assert_eq!(report.overall_certainty, CauseCertainty::Confirmed);
    let kb001 = report
        .causes
        .iter()
        .find(|c| c.rule_id == "KB-001")
        .expect("KB-001 must match");
    assert_eq!(kb001.certainty, CauseCertainty::Confirmed);
    assert_eq!(
        kb001.suggested_action,
        Some(CompatActionKind::AttachWin11Assist)
    );
    assert_eq!(
        kb001.suggested_mutations,
        vec![
            RecoveryMutation::FallbackStandardUefi,
            RecoveryMutation::AttachWin11AssistMedia,
        ]
    );
}

/// R5: Reproduced rules KB-008 and KB-009 are capped at CauseCertainty::Possible.
#[test]
fn r5_reproduced_rules_capped_at_possible() {
    let engine = DefaultCompatEngine::new();

    // KB-008: whpx_irqchip_off == false matches
    let plan_irqchip_on = base_launch_plan(AcceleratorKind::Whpx, "Westmere", false);
    let snap_kb008 = ExecutionSnapshot {
        plan: &plan_irqchip_on,
        exit_code: Some(1),
        elapsed_secs: 5,
        qmp_state: None,
        stderr_lines: vec!["whpx: injection failed, MSI (0, 0) delivery: 0".to_string()],
        stdout_lines: Vec::new(),
    };
    let rep_kb008 = engine.diagnose(&snap_kb008);
    assert_eq!(rep_kb008.overall_certainty, CauseCertainty::Possible);
    let c8 = rep_kb008
        .causes
        .iter()
        .find(|c| c.rule_id == "KB-008")
        .expect("KB-008 must match when whpx_irqchip_off is false");
    assert_eq!(c8.confidence, ConfidenceTier::Reproduced);
    assert_eq!(c8.certainty, CauseCertainty::Possible);
    assert_eq!(
        c8.suggested_mutations,
        vec![RecoveryMutation::SetWhpxIrqchip(WhpxIrqchipMode::Off)]
    );

    // KB-008 must NOT match if whpx_irqchip_off is already true
    let plan_irqchip_off = base_launch_plan(AcceleratorKind::Whpx, "Westmere", true);
    let snap_kb008_filtered = ExecutionSnapshot {
        plan: &plan_irqchip_off,
        ..snap_kb008
    };
    let rep_filtered = engine.diagnose(&snap_kb008_filtered);
    assert!(rep_filtered.causes.iter().all(|c| c.rule_id != "KB-008"));

    // KB-009: unsupported CPU / Hyper-V feature
    let snap_kb009 = ExecutionSnapshot {
        plan: &plan_irqchip_on,
        exit_code: Some(1),
        elapsed_secs: 2,
        qmp_state: None,
        stderr_lines: vec![
            "qemu-system-x86_64: warning: host doesn't support requested feature: CPUID.01H:ECX.avx"
                .to_string(),
        ],
        stdout_lines: Vec::new(),
    };
    let rep_kb009 = engine.diagnose(&snap_kb009);
    assert_eq!(rep_kb009.overall_certainty, CauseCertainty::Possible);
    let c9 = rep_kb009
        .causes
        .iter()
        .find(|c| c.rule_id == "KB-009")
        .expect("KB-009 must match");
    assert_eq!(c9.certainty, CauseCertainty::Possible);
    assert_eq!(
        c9.suggested_mutations,
        vec![
            RecoveryMutation::DisableHyperVEnlightenments,
            RecoveryMutation::SetCpuModel(CpuModelPreset::Westmere),
        ]
    );
}

/// R6: Boot stall detection on WHPX + Skylake-Client -> Possible KB-003; Paused VM does NOT stall.
#[test]
fn r6_boot_stall_and_paused_guard() {
    let engine = DefaultCompatEngine::new();
    let plan = base_launch_plan(AcceleratorKind::Whpx, "Skylake-Client", false);

    // Running >= 45s -> triggers KB-003 as Possible
    let stall_snap = ExecutionSnapshot {
        plan: &plan,
        exit_code: None,
        elapsed_secs: 60,
        qmp_state: Some(VmRunState::Running),
        stderr_lines: Vec::new(),
        stdout_lines: Vec::new(),
    };
    let report = engine.diagnose(&stall_snap);
    assert_eq!(report.overall_certainty, CauseCertainty::Possible);
    assert_eq!(report.causes.len(), 1);
    assert_eq!(report.causes[0].rule_id, "KB-003");
    assert_eq!(report.causes[0].certainty, CauseCertainty::Possible);
    assert_eq!(
        report.causes[0].suggested_mutations,
        vec![RecoveryMutation::SetCpuModel(CpuModelPreset::Westmere)]
    );
    assert!(report.causes[0].evidence.iter().any(|e| matches!(
        e,
        DiagnosticEvidence::BootStall {
            elapsed_secs: 60,
            threshold_secs: 45
        }
    )));

    // Paused VM -> must NOT trigger boot stall
    let paused_snap = ExecutionSnapshot {
        plan: &plan,
        exit_code: None,
        elapsed_secs: 120,
        qmp_state: Some(VmRunState::Paused),
        stderr_lines: Vec::new(),
        stdout_lines: Vec::new(),
    };
    let paused_report = engine.diagnose(&paused_snap);
    assert_eq!(paused_report.overall_certainty, CauseCertainty::Unknown);
    assert!(paused_report.causes.is_empty());

    // Clean exit (code 0) -> must NOT trigger boot stall
    let clean_exit_snap = ExecutionSnapshot {
        plan: &plan,
        exit_code: Some(0),
        elapsed_secs: 120,
        qmp_state: Some(VmRunState::Stopped),
        stderr_lines: Vec::new(),
        stdout_lines: Vec::new(),
    };
    let clean_report = engine.diagnose(&clean_exit_snap);
    assert_eq!(clean_report.overall_certainty, CauseCertainty::Unknown);
    assert!(clean_report.causes.is_empty());
}

/// R7: Hypothesis confidence tier NEVER enters causes, NEVER elevates certainty,
/// and NEVER enters RecoverySession automatic queue.
#[test]
fn r7_hypothesis_guardrail() {
    let custom_toml = r#"
schema_version = 1

[[rules]]
id = "KB-HYP-1"
confidence = "hypothesis"
description = "Unverified theory about experimental PCIe ACS errors."

[rules.symptom]
fatal_stderr_any = ["experimental acs glitch"]
summary_key = "compat.diag.hyp1"
suggested_mutations = [
    { type = "set_cpu_model", model = "nehalem" },
    { type = "switch_accelerator", accelerator = "tcg" },
]
"#;
    let kb = KbRegistry::from_toml(custom_toml).expect("valid custom KB");
    let engine = DefaultCompatEngine::with_kb(kb);
    let plan = base_launch_plan(AcceleratorKind::Whpx, "Skylake-Client", false);
    let snapshot = ExecutionSnapshot {
        plan: &plan,
        exit_code: Some(1),
        elapsed_secs: 3,
        qmp_state: None,
        stderr_lines: vec!["qemu: experimental acs glitch detected".to_string()],
        stdout_lines: Vec::new(),
    };

    let report = engine.diagnose(&snapshot);
    assert_eq!(report.overall_certainty, CauseCertainty::Unknown);
    assert!(
        report.causes.is_empty(),
        "Hypothesis must never enter causes"
    );
    assert_eq!(report.investigative_notes.len(), 1);
    assert!(report.investigative_notes[0].contains("KB-HYP-1"));

    // Empty resolution trace -> RecoverySession must have ZERO candidates
    let empty_resolution = CompatResolution {
        readiness: LaunchReadiness::Ready,
        plan: plan.clone(),
        diagnostics: Vec::new(),
        trace: DecisionTrace::default(),
    };
    let session = engine.start_recovery(base_win11_vm(), &report, &empty_resolution);
    assert!(session.remaining_candidates().is_empty());
    assert!(session.is_exhausted());
}

/// R8: Unknown on unmatched stderr, split_tagged_logs, sanitize_log_line (Windows/Linux/macOS),
/// and KB symptom validation errors.
#[test]
fn r8_unknown_log_splitting_sanitization_and_kb_validation() {
    let engine = DefaultCompatEngine::new();
    let plan = base_launch_plan(AcceleratorKind::Tcg, "qemu64", false);

    let tagged = vec![
        r"[stdout] Booting from C:\Users\samuel\Desktop\RustQ\win11.iso".to_string(),
        r"[stderr] Error opening C:/Users/samuel/VMs/disk.qcow2 and /home/alice/vm.img".to_string(),
        "[stderr] macOS path /Users/bob/Library/Application Support/RustQ/vars.fd failed"
            .to_string(),
        "untagged trailing line".to_string(),
    ];
    let (stderr_lines, stdout_lines) = split_tagged_logs(&tagged);
    assert_eq!(stdout_lines.len(), 1);
    assert_eq!(stderr_lines.len(), 3);
    assert!(stdout_lines[0].starts_with("Booting from"));
    assert!(stderr_lines[0].starts_with("Error opening"));
    assert_eq!(stderr_lines[2], "untagged trailing line");

    // Verify pure-std redaction across Windows (\ and /), Linux, and macOS
    assert_eq!(
        sanitize_log_line(r"Loading C:\Users\samuel\Documents\disk.qcow2"),
        r"Loading C:\Users\<USER>\Documents\disk.qcow2"
    );
    assert_eq!(
        sanitize_log_line("Loading D:/Users/Jane.Doe/VMs/vm.img"),
        "Loading D:/Users/<USER>/VMs/vm.img"
    );
    assert_eq!(
        sanitize_log_line("open /home/alice/vms/disk.qcow2 failed"),
        "open /home/<USER>/vms/disk.qcow2 failed"
    );
    assert_eq!(
        sanitize_log_line("open /Users/bob/VMs/disk.qcow2 failed"),
        "open /Users/<USER>/VMs/disk.qcow2 failed"
    );

    let excerpt = sanitize_logs_for_issue(&stderr_lines, 2);
    assert_eq!(excerpt.len(), 2);
    assert!(excerpt[0].contains("/Users/<USER>/Library"));
    assert!(!excerpt[0].contains("bob"));

    // Unmatched stderr -> Unknown
    let snapshot = ExecutionSnapshot {
        plan: &plan,
        exit_code: Some(1),
        elapsed_secs: 2,
        qmp_state: None,
        stderr_lines,
        stdout_lines,
    };
    let report = engine.diagnose(&snapshot);
    assert_eq!(report.overall_certainty, CauseCertainty::Unknown);
    assert!(report.causes.is_empty());
    assert_eq!(
        report.last_error_line.as_deref(),
        Some("untagged trailing line")
    );
    assert!(
        report
            .sanitized_log_excerpt
            .iter()
            .all(|l| !l.contains("alice") && !l.contains("samuel") && !l.contains("bob"))
    );

    // KB symptom validation errors
    let empty_signals = r#"
schema_version = 1
[[rules]]
id = "BAD-1"
confidence = "confirmed"
[rules.symptom]
summary_key = "bad.empty"
"#;
    assert!(matches!(
        KbRegistry::from_toml(empty_signals),
        Err(KbError::EmptySymptomSignals { .. })
    ));

    let empty_pattern = r#"
schema_version = 1
[[rules]]
id = "BAD-2"
confidence = "confirmed"
[rules.symptom]
fatal_stderr_any = ["   "]
summary_key = "bad.pattern"
"#;
    assert!(matches!(
        KbRegistry::from_toml(empty_pattern),
        Err(KbError::EmptySymptomPattern { .. })
    ));

    let empty_summary = r#"
schema_version = 1
[[rules]]
id = "BAD-3"
confidence = "confirmed"
[rules.symptom]
fatal_stderr_any = ["boom"]
summary_key = ""
"#;
    assert!(matches!(
        KbRegistry::from_toml(empty_summary),
        Err(KbError::EmptySymptomSummaryKey { .. })
    ));

    let zero_stall = r#"
schema_version = 1
[[rules]]
id = "BAD-4"
confidence = "confirmed"
[rules.symptom]
boot_stall_after_secs = 0
summary_key = "bad.stall"
"#;
    assert!(matches!(
        KbRegistry::from_toml(zero_stall),
        Err(KbError::ZeroBootStallThreshold { .. })
    ));
}

/// R9: RecoverySession priority (Confirmed -> Possible -> solver runner_ups), deduplication,
/// no-op filtering, MAX_AUTO_ATTEMPTS cap, single-variable isolation & disk/NVRAM immutability.
#[test]
fn r9_recovery_priority_dedup_isolation_and_immutability() {
    let engine = DefaultCompatEngine::new();
    let host = host_win11_intel_hybrid();
    let qemu = qemu_win11_standard();
    let baseline = base_win11_vm();

    let resolution = engine.resolve(&CompatRequest {
        host: &host,
        qemu: &qemu,
        spec: &baseline,
        iso_facts: None,
        policy: PolicyMode::Automatic,
    });

    // Trigger both Confirmed (KB-001) and Possible (KB-008 + KB-009) simultaneously.
    let plan = base_launch_plan(AcceleratorKind::Whpx, "Skylake-Client", false);
    let snapshot = ExecutionSnapshot {
        plan: &plan,
        exit_code: Some(1),
        elapsed_secs: 5,
        qmp_state: None,
        stderr_lines: vec![
            "SMM is not supported by the current accelerator".to_string(),
            "whpx: injection failed".to_string(),
            "host doesn't support requested feature".to_string(),
        ],
        stdout_lines: Vec::new(),
    };
    let diagnosis = engine.diagnose(&snapshot);
    assert_eq!(diagnosis.overall_certainty, CauseCertainty::Confirmed);

    let mut session = engine.start_recovery(baseline.clone(), &diagnosis, &resolution);

    // Check priority ordering in queue: Confirmed (KB-001) comes before Possible (KB-008, KB-009),
    // which come before SolverRunnerUp.
    let remaining: Vec<_> = session
        .remaining_candidates()
        .into_iter()
        .cloned()
        .collect();
    assert!(remaining.len() >= 4);
    assert!(matches!(
        &remaining[0].source,
        RecoverySource::DiagnosedRule {
            rule_id,
            certainty: CauseCertainty::Confirmed
        } if rule_id == "KB-001"
    ));
    assert_eq!(
        remaining[0].mutation,
        RecoveryMutation::FallbackStandardUefi
    );
    assert_eq!(
        remaining[1].mutation,
        RecoveryMutation::AttachWin11AssistMedia
    );
    assert!(matches!(
        &remaining[2].source,
        RecoverySource::DiagnosedRule {
            certainty: CauseCertainty::Possible,
            ..
        }
    ));

    // Verify deduplication: no mutation appears twice in remaining_candidates
    let mut unique = std::collections::HashSet::new();
    for cand in &remaining {
        assert!(
            unique.insert(cand.mutation.clone()),
            "duplicate mutation in queue: {:?}",
            cand.mutation
        );
    }

    // Run up to MAX_AUTO_ATTEMPTS and verify single-variable non-cumulative isolation
    // plus strict disk/identity immutability.
    for expected_idx in 1..=MAX_AUTO_ATTEMPTS {
        let attempt = session
            .next_attempt()
            .expect("should yield attempt within MAX_AUTO_ATTEMPTS")
            .clone();
        assert_eq!(attempt.index, expected_idx);

        // Disk, extra_disks, id, name, architecture are ALWAYS untouched
        assert_eq!(attempt.spec.id, baseline.id);
        assert_eq!(attempt.spec.name, baseline.name);
        assert_eq!(attempt.spec.architecture, baseline.architecture);
        assert_eq!(attempt.spec.disk_path, baseline.disk_path);
        assert_eq!(attempt.spec.disk_format, baseline.disk_format);
        assert_eq!(attempt.spec.disk_size_gib, baseline.disk_size_gib);
        assert_eq!(attempt.spec.extra_disks, baseline.extra_disks);

        // Verify attempt 3 (SetWhpxIrqchip(Off)) did NOT accumulate attempt 1's secure_boot=false!
        if attempt.candidate.mutation == RecoveryMutation::SetWhpxIrqchip(WhpxIrqchipMode::Off) {
            assert_eq!(
                attempt.spec.security.secure_boot,
                baseline.security.secure_boot
            );
            assert_eq!(
                attempt.spec.security.tpm_enabled,
                baseline.security.tpm_enabled
            );
            assert_eq!(attempt.spec.qemu_tuning.whpx_irqchip, WhpxIrqchipMode::Off);
        }

        assert!(session.record_outcome(AttemptOutcome::Failed {
            reason: "still failed".to_string()
        }));
    }

    // Cap enforced at MAX_AUTO_ATTEMPTS
    assert!(session.is_exhausted());
    assert!(session.next_attempt().is_none());

    // No-op check on apply_mutation
    assert!(
        apply_mutation(
            &baseline,
            &RecoveryMutation::SetCpuModel(CpuModelPreset::SkylakeClient)
        )
        .is_none()
    );
}

/// R10: RecoverySession lifecycle (Succeeded -> commit_spec, revert_to_baseline, manual override)
/// and SafeToggleFlag idempotency.
#[test]
fn r10_recovery_lifecycle_commit_revert_and_manual_override() {
    let engine = DefaultCompatEngine::new();
    let baseline = base_win11_vm();
    let plan = base_launch_plan(AcceleratorKind::Whpx, "Skylake-Client", false);
    let snapshot = ExecutionSnapshot {
        plan: &plan,
        exit_code: Some(1),
        elapsed_secs: 1,
        qmp_state: None,
        stderr_lines: vec!["WHvCreatePartition failed".to_string()],
        stdout_lines: Vec::new(),
    };
    let diagnosis = engine.diagnose(&snapshot);
    let resolution = CompatResolution {
        readiness: LaunchReadiness::Ready,
        plan,
        diagnostics: Vec::new(),
        trace: DecisionTrace::default(),
    };

    let mut session = engine.start_recovery(baseline.clone(), &diagnosis, &resolution);
    let first = session.next_attempt().expect("first attempt").clone();
    assert_eq!(
        first.candidate.mutation,
        RecoveryMutation::SwitchAccelerator(AcceleratorKind::Tcg)
    );
    assert_eq!(first.spec.accelerator, AcceleratorKind::Tcg);

    // Record success -> commits spec and marks session exhausted
    assert!(session.record_outcome(AttemptOutcome::Succeeded));
    assert!(session.is_exhausted());
    assert_eq!(
        session.commit_spec().map(|s| s.accelerator),
        Some(AcceleratorKind::Tcg)
    );
    // Double-recording on non-pending attempt returns false
    assert!(!session.record_outcome(AttemptOutcome::Succeeded));

    // Revert clears committed spec and returns baseline
    let reverted = session.revert_to_baseline().clone();
    assert_eq!(reverted, baseline);
    assert!(session.commit_spec().is_none());

    // Manual override applies directly to baseline even after auto queue is drained
    let manual = session
        .apply_manual_mutation(
            RecoveryMutation::ToggleSafeFlag(SafeToggleFlag::NoReboot),
            "compat.recovery.manual.no_reboot",
        )
        .expect("manual toggle should apply")
        .clone();
    assert_eq!(manual.candidate.source, RecoverySource::ManualOverride);
    assert_eq!(manual.spec.accelerator, baseline.accelerator);
    assert!(
        manual
            .spec
            .qemu_tuning
            .extra_args
            .contains(&"-no-reboot".to_string())
    );

    // SafeToggleFlag is a no-op if already present
    assert!(
        apply_mutation(
            &manual.spec,
            &RecoveryMutation::ToggleSafeFlag(SafeToggleFlag::NoReboot)
        )
        .is_none()
    );

    assert!(session.record_outcome(AttemptOutcome::Succeeded));
    assert_eq!(session.commit_spec(), Some(&manual.spec));
}

#[test]
fn disk_write_lock_confirmed_and_sanitized() {
    let engine = DefaultCompatEngine::new();
    let plan = base_launch_plan(AcceleratorKind::Kvm, "Westmere", false);
    let snapshot = ExecutionSnapshot {
        plan: &plan,
        exit_code: Some(1),
        elapsed_secs: 1,
        qmp_state: None,
        stderr_lines: vec![
            r#"qemu-system-x86_64: -drive file=/home/alice/.local/share/RustQ/machines/mint/disk.qcow2,format=qcow2,if=virtio: Failed to get "write" lock"#.to_string(),
            "Is another process using the image [/home/alice/.local/share/RustQ/machines/mint/disk.qcow2]?".to_string(),
        ],
        stdout_lines: Vec::new(),
    };

    let report = engine.diagnose(&snapshot);
    assert_eq!(report.overall_certainty, CauseCertainty::Confirmed);

    let cause = report
        .causes
        .iter()
        .find(|c| c.rule_id == "KB-010")
        .expect("KB-010 must match disk write lock failure");
    assert_eq!(cause.certainty, CauseCertainty::Confirmed);
    assert_eq!(cause.summary_key, "compat.diag.kb010.disk_write_lock");
    assert!(cause.suggested_mutations.is_empty());
    assert!(!cause.evidence.is_empty());

    for item in &cause.evidence {
        match item {
            DiagnosticEvidence::FatalStderr { matched_line, .. }
            | DiagnosticEvidence::StderrMatch { matched_line, .. }
            | DiagnosticEvidence::StdoutMatch { matched_line, .. } => {
                assert!(
                    matched_line.contains("/home/<USER>/"),
                    "expected anonymized path in evidence line: {matched_line}"
                );
                assert!(
                    !matched_line.contains("/home/alice"),
                    "unexpected raw username in evidence line: {matched_line}"
                );
            }
            DiagnosticEvidence::BootStall { .. } | DiagnosticEvidence::ExitCode { .. } => {}
        }
    }

    assert!(!report.sanitized_log_excerpt.is_empty());
    for line in &report.sanitized_log_excerpt {
        assert!(
            line.contains("/home/<USER>/"),
            "expected anonymized path in sanitized excerpt: {line}"
        );
        assert!(
            !line.contains("/home/alice"),
            "unexpected raw username in sanitized excerpt: {line}"
        );
    }
}
