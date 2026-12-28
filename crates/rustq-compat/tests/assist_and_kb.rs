use std::collections::BTreeSet;
use std::path::PathBuf;

use rustq_compat::facts::{
    AcceleratorAvailability, AcceleratorProbe, CpuFeatureBits, CpuTopology, CpuVendor,
};
use rustq_compat::{
    AccelBits, AuxMediaPlan, BinaryFingerprint, CompatEngine, CompatRequest, DefaultCompatEngine,
    DetectedIsoOs, DeviceBits, DiagnosticSeverity, DisplayBits, FirmwareArtifact,
    FirmwareDeliveryBits, FirmwareMetaSource, HostCpuFacts, HostFacts, HostMemoryFacts, HostOsInfo,
    IsaLevel, IsoFacts, IsoInspectionConfidence, KbError, KbRegistry, PolicyMode,
    ProbeCompleteness, QemuFacts, SemVer, TpmBackendBits, TriState,
};
use rustq_core::{
    AcceleratorKind, Architecture, AssistMediaPolicy, BootOrder, DiskFormat, FirmwareMode,
    GuestOsProfile, NetworkConfig, QemuTuningConfig, Resolution, SecurityConfig, TpmModel, VmSpec,
};

fn win_host_whpx() -> HostFacts {
    HostFacts {
        os: HostOsInfo::Windows {
            build: Some(26100),
            whpx_enabled: TriState::Yes,
        },
        arch: Architecture::X86_64,
        cpu: HostCpuFacts {
            vendor: CpuVendor::Intel,
            topology: CpuTopology::Uniform {
                logical_cpus: 8,
                physical_cores: Some(4),
            },
            isa_level: IsaLevel::X86V3,
            features: CpuFeatureBits::SSE4_2
                .union(CpuFeatureBits::POPCNT)
                .union(CpuFeatureBits::AES)
                .union(CpuFeatureBits::AVX)
                .union(CpuFeatureBits::AVX2),
            logical_cpus: 8,
            brand_string: Some("Intel Core i7".to_string()),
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

fn qemu_no_tpm() -> QemuFacts {
    QemuFacts {
        fingerprint: BinaryFingerprint {
            path: PathBuf::from("qemu-system-x86_64.exe"),
            size_bytes: 1_000_000,
            mtime_unix_secs: 1_700_000_000,
        },
        version: SemVer::new(10, 0, 0),
        target_arch: Architecture::X86_64,
        completeness: ProbeCompleteness::Complete,
        accelerators: AccelBits::WHPX.union(AccelBits::TCG),
        machines: BTreeSet::from(["q35".to_string(), "pc".to_string()]),
        cpu_models: BTreeSet::from([
            "max".to_string(),
            "Haswell".to_string(),
            "Nehalem".to_string(),
            "qemu64".to_string(),
        ]),
        devices: DeviceBits::VIRTIO_VGA
            .union(DeviceBits::VIRTIO_NET_PCI)
            .union(DeviceBits::E1000)
            .union(DeviceBits::QEMU_XHCI)
            .union(DeviceBits::USB_TABLET)
            .union(DeviceBits::USB_KBD),
        tpm_backends: TpmBackendBits::EMPTY,
        displays: DisplayBits::GTK.union(DisplayBits::SDL),
        firmwares: vec![FirmwareArtifact {
            id: "ovmf-std".to_string(),
            arch: Architecture::X86_64,
            code_path: PathBuf::from("edk2-x86_64-code.fd"),
            vars_template_path: Some(PathBuf::from("edk2-i386-vars.fd")),
            secure_boot: false,
            requires_smm: false,
            enrolled_ms_keys: false,
            delivery_modes: FirmwareDeliveryBits::SPLIT_PFLASH
                .union(FirmwareDeliveryBits::COMBINED_BIOS),
            metadata_source: FirmwareMetaSource::QemuJsonDescriptor,
        }],
        swtpm: None,
        has_chardev_qemu_vdagent: false,
    }
}

fn base_vm(guest_os: GuestOsProfile, memory_mib: u32, policy: AssistMediaPolicy) -> VmSpec {
    VmSpec {
        id: "win11-assist-vm".to_string(),
        name: "Win11 Assist VM".to_string(),
        architecture: Architecture::X86_64,
        cpu_cores: 4,
        memory_mib,
        disk_path: PathBuf::from("machines/win11-assist-vm/disk.qcow2"),
        disk_format: DiskFormat::Qcow2,
        disk_size_gib: 64,
        iso_path: Some(PathBuf::from("installer.iso")),
        accelerator: AcceleratorKind::Auto,
        guest_resolution: Resolution::new(1920, 1080),
        auto_guest_resolution: true,
        clipboard_sharing: true,
        extra_disks: Vec::new(),
        firmware: FirmwareMode::Uefi,
        boot_order: BootOrder::IsoThenDisk,
        network: NetworkConfig::default(),
        qemu_tuning: QemuTuningConfig::default(),
        security: SecurityConfig {
            secure_boot: false,
            tpm_enabled: false,
            tpm_model: TpmModel::Crb,
            win11_assist: policy,
        },
        guest_os,
    }
}

#[test]
fn auto_generic_profile_with_verified_win11_iso_attaches_assist_and_emits_info() {
    let engine = DefaultCompatEngine::new();
    let host = win_host_whpx();
    let qemu = qemu_no_tpm();
    let spec = base_vm(GuestOsProfile::Generic, 4096, AssistMediaPolicy::Auto);
    let iso = IsoFacts {
        detected_os: DetectedIsoOs::Windows11 {
            build: Some(26100),
            image_name: Some("Windows 11 Pro".to_string()),
        },
        confidence: IsoInspectionConfidence::Verified,
        has_windows_installer_layout: true,
        has_efi_boot: true,
        wim_build: Some(26100),
        image_name: Some("Windows 11 Pro".to_string()),
        ..Default::default()
    };

    let res = engine.resolve(&CompatRequest {
        host: &host,
        qemu: &qemu,
        spec: &spec,
        iso_facts: Some(&iso),
        policy: PolicyMode::Automatic,
    });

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
    assert!(
        res.diagnostics.iter().any(
            |d| d.code == "COMPAT-ISO-WIN11-DETECTED" && d.severity == DiagnosticSeverity::Info
        )
    );
}

#[test]
fn auto_win11_profile_with_verified_linux_iso_suppresses_assist_and_warns_mismatch() {
    let engine = DefaultCompatEngine::new();
    let host = win_host_whpx();
    let qemu = qemu_no_tpm();
    let spec = base_vm(GuestOsProfile::Windows11, 4096, AssistMediaPolicy::Auto);
    let iso = IsoFacts {
        detected_os: DetectedIsoOs::Linux,
        confidence: IsoInspectionConfidence::Verified,
        has_efi_boot: true,
        ..Default::default()
    };

    let res = engine.resolve(&CompatRequest {
        host: &host,
        qemu: &qemu,
        spec: &spec,
        iso_facts: Some(&iso),
        policy: PolicyMode::Automatic,
    });

    assert!(res.plan.auxiliary_media.is_empty());
    assert!(
        res.diagnostics
            .iter()
            .any(|d| d.code == "COMPAT-ISO-PROFILE-MISMATCH"
                && d.severity == DiagnosticSeverity::Warning)
    );
}

#[test]
fn force_enable_on_generic_profile_with_unknown_iso_sets_bypass_ram_when_under_4gib() {
    let engine = DefaultCompatEngine::new();
    let host = win_host_whpx();
    let qemu = qemu_no_tpm();
    let spec = base_vm(
        GuestOsProfile::Generic,
        2048,
        AssistMediaPolicy::ForceEnable,
    );
    let iso = IsoFacts::default();

    let res = engine.resolve(&CompatRequest {
        host: &host,
        qemu: &qemu,
        spec: &spec,
        iso_facts: Some(&iso),
        policy: PolicyMode::Automatic,
    });

    assert!(
        res.plan
            .auxiliary_media
            .contains(&AuxMediaPlan::Win11UnattendIso {
                bypass_tpm: true,
                bypass_secboot: true,
                bypass_ram: true,
                bypass_cpu: true,
            })
    );
    assert!(
        res.diagnostics
            .iter()
            .any(|d| d.code == "COMPAT-WIN11-ASSIST-FORCED"
                && d.severity == DiagnosticSeverity::Info)
    );
}

#[test]
fn disable_policy_suppresses_win11_assist_even_without_tpm() {
    let engine = DefaultCompatEngine::new();
    let host = win_host_whpx();
    let qemu = qemu_no_tpm();
    let spec = base_vm(GuestOsProfile::Windows11, 4096, AssistMediaPolicy::Disable);

    let res = engine.resolve(&CompatRequest {
        host: &host,
        qemu: &qemu,
        spec: &spec,
        iso_facts: None,
        policy: PolicyMode::Automatic,
    });

    assert!(res.plan.auxiliary_media.is_empty());
    assert!(
        res.diagnostics
            .iter()
            .any(|d| d.code == "COMPAT-TPM-DEGRADED")
    );
}

#[test]
fn legacy_vm_toml_without_win11_assist_deserializes_to_auto() {
    let legacy_toml = r#"
id = "win11-legacy"
name = "Windows 11 Legacy"
architecture = "x86_64"
cpu_cores = 4
memory_mib = 4096
disk_path = "machines/win11-legacy/disk.qcow2"
disk_format = "qcow2"
disk_size_gib = 64
accelerator = "auto"
firmware = "uefi"
boot_order = "disk_then_iso"

[guest_resolution]
width = 1920
height = 1080

[security]
secure_boot = true
tpm_enabled = true
tpm_model = "crb"
"#;

    let spec: VmSpec = toml::from_str(legacy_toml).expect("legacy vm.toml must deserialize");
    assert_eq!(spec.security.win11_assist, AssistMediaPolicy::Auto);
}

#[test]
fn kb_from_toml_for_version_enforces_min_rustq_version() {
    let future_kb = r#"
schema_version = 1
min_rustq_version = "9.9.0"

[[rules]]
id = "KB-FUTURE"
confidence = "confirmed"
[[rules.effects]]
type = "strip_cpu_flags"
flags = ["hle"]
reason_key = "test.reason"
"#;

    let err = KbRegistry::from_toml_for_version(future_kb, SemVer::new(0, 4, 0))
        .expect_err("future min_rustq_version must be rejected");
    assert!(matches!(
        err,
        KbError::IncompatibleRustqVersion { ref required, ref current }
        if required == "9.9.0" && current == "0.4.0"
    ));

    let bad_ver_kb = r#"
schema_version = 1
min_rustq_version = "not-a-version"
rules = []
"#;
    let err = KbRegistry::from_toml_for_version(bad_ver_kb, SemVer::new(0, 4, 0))
        .expect_err("malformed min_rustq_version must be rejected");
    assert!(matches!(err, KbError::InvalidMinRustqVersion(_)));

    let compat_kb = r#"
schema_version = 1
min_rustq_version = "0.1.0"

[[rules]]
id = "KB-COMPAT"
confidence = "confirmed"
[[rules.effects]]
type = "strip_cpu_flags"
flags = ["hle"]
reason_key = "test.reason"
"#;
    let registry = KbRegistry::from_toml_for_version(compat_kb, SemVer::new(0, 4, 0))
        .expect("compatible min_rustq_version must be accepted");
    assert_eq!(registry.rules().len(), 1);
}

#[test]
fn three_layer_kb_merge_enforces_local_over_remote_over_embedded() {
    let embedded = KbRegistry::embedded();
    assert!(embedded.rules().iter().any(|r| r.id == "KB-001"));

    let remote_toml = r#"
schema_version = 1
min_rustq_version = "0.1.0"

[[rules]]
id = "KB-001"
confidence = "confirmed"
description = "remote override of KB-001"
[[rules.effects]]
type = "strip_cpu_flags"
flags = ["hle"]
reason_key = "test.reason"

[[rules]]
id = "KB-REMOTE-ONLY"
confidence = "reproduced"
description = "remote only rule"
[[rules.effects]]
type = "strip_cpu_flags"
flags = ["hle"]
reason_key = "test.reason"
"#;
    let remote = KbRegistry::from_toml_for_version(remote_toml, SemVer::new(0, 4, 0))
        .expect("remote layer valid");

    let local_toml = r#"
schema_version = 1
min_rustq_version = "0.1.0"

[[rules]]
id = "KB-001"
confidence = "confirmed"
description = "local override of KB-001"
[[rules.effects]]
type = "strip_cpu_flags"
flags = ["hle"]
reason_key = "test.reason"
"#;
    let local = KbRegistry::from_toml_for_version(local_toml, SemVer::new(0, 4, 0))
        .expect("local layer valid");

    let merged = KbRegistry::merge_layers(&[embedded, remote, local]);

    let kb001 = merged
        .rules()
        .iter()
        .find(|r| r.id == "KB-001")
        .expect("KB-001 present");
    assert_eq!(kb001.description, "local override of KB-001");

    let remote_only = merged
        .rules()
        .iter()
        .find(|r| r.id == "KB-REMOTE-ONLY")
        .expect("KB-REMOTE-ONLY preserved from remote layer");
    assert_eq!(remote_only.description, "remote only rule");
}
