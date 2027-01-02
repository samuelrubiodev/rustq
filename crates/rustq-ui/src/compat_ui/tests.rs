use std::collections::{BTreeMap, BTreeSet};

use rustq_compat::kb::schema::ConfidenceTier;
use rustq_compat::{CompatDiagnostic, DiagnosticSeverity, PolicyMode};
use rustq_core::{AppLanguage, AppSettings};

use super::{deduplicated_diagnostic_messages, localize_diagnostic, policy_mode_for_settings};
use crate::i18n::Translator;

fn collect_toml_entries(
    table: &toml::map::Map<String, toml::Value>,
    prefix: &str,
    out: &mut BTreeMap<String, String>,
) {
    for (k, v) in table {
        let full = if prefix.is_empty() {
            k.clone()
        } else {
            format!("{prefix}.{k}")
        };
        match v {
            toml::Value::Table(inner) => collect_toml_entries(inner, &full, out),
            toml::Value::String(s) => {
                out.insert(full, s.clone());
            }
            _ => {}
        }
    }
}

fn collect_kb_summary_keys(value: &toml::Value, out: &mut BTreeSet<String>) {
    match value {
        toml::Value::Table(tbl) => {
            for (k, v) in tbl {
                if k == "summary_key"
                    && let Some(s) = v.as_str()
                {
                    out.insert(s.to_string());
                } else {
                    collect_kb_summary_keys(v, out);
                }
            }
        }
        toml::Value::Array(items) => {
            for item in items {
                collect_kb_summary_keys(item, out);
            }
        }
        _ => {}
    }
}

#[test]
fn active_policy_mode_is_strict_only_when_advanced_and_strict_enabled() {
    let mut s = AppSettings::default();
    assert_eq!(policy_mode_for_settings(&s), PolicyMode::Automatic);

    s.strict_compat_policy = true;
    assert_eq!(
        policy_mode_for_settings(&s),
        PolicyMode::Automatic,
        "Simple Mode must always remain Automatic even if strict_compat_policy is true"
    );

    s.advanced_mode = true;
    s.strict_compat_policy = false;
    assert_eq!(policy_mode_for_settings(&s), PolicyMode::Automatic);

    s.strict_compat_policy = true;
    assert_eq!(policy_mode_for_settings(&s), PolicyMode::Strict);
}

#[test]
fn es_and_en_locale_files_have_exact_key_parity_and_no_legacy_hints() {
    let es_raw = include_str!("../../../../resources/locales/es.toml");
    let en_raw = include_str!("../../../../resources/locales/en.toml");

    assert!(!es_raw.contains("secure_boot_hint"));
    assert!(!es_raw.contains("tpm_hint"));
    assert!(!en_raw.contains("secure_boot_hint"));
    assert!(!en_raw.contains("tpm_hint"));

    let es_val: toml::Value = toml::from_str(es_raw).expect("valid es.toml");
    let en_val: toml::Value = toml::from_str(en_raw).expect("valid en.toml");

    let mut es_entries = BTreeMap::new();
    let mut en_entries = BTreeMap::new();
    collect_toml_entries(es_val.as_table().unwrap(), "", &mut es_entries);
    collect_toml_entries(en_val.as_table().unwrap(), "", &mut en_entries);

    let es_keys: BTreeSet<_> = es_entries.keys().cloned().collect();
    let en_keys: BTreeSet<_> = en_entries.keys().cloned().collect();

    let missing_in_en: Vec<_> = es_keys.difference(&en_keys).collect();
    let missing_in_es: Vec<_> = en_keys.difference(&es_keys).collect();
    assert!(
        missing_in_en.is_empty() && missing_in_es.is_empty(),
        "Locale key mismatch! missing in en: {missing_in_en:?}, missing in es: {missing_in_es:?}"
    );

    let forbidden = [
        "{:?}",
        "AcceleratorLacksSmm",
        "QemuMissingTpmDevice",
        "SwtpmBinaryMissing",
    ];
    for (lang, entries) in [("es", &es_entries), ("en", &en_entries)] {
        for (key, text) in entries {
            for pat in forbidden {
                assert!(
                    !text.contains(pat),
                    "Locale {lang} key '{key}' contains forbidden internal token '{pat}': {text}"
                );
            }
        }
    }
}

#[test]
fn all_kb_and_solver_summary_keys_are_translated_in_es_and_en() {
    let kb_raw = include_str!("../../../rustq-compat/data/default-kb.toml");
    let kb_val: toml::Value = toml::from_str(kb_raw).expect("valid default-kb.toml");

    let mut required_keys = BTreeSet::new();
    collect_kb_summary_keys(&kb_val, &mut required_keys);

    for solver_key in [
        "compat.firmware.secboot_degraded",
        "compat.firmware.uefi_required",
        "compat.firmware.uefi_upgraded",
        "compat.firmware.none_found",
        "compat.tpm.degraded",
        "compat.win11_assist.attached",
        "compat.win11_assist.forced",
        "compat.iso.profile_mismatch",
        "compat.iso.win11_detected",
        "compat.accel.pinned_unavailable",
        "compat.accel.none_available",
        "compat.accel.availability_unverified",
        "compat.accel.cross_arch_tcg",
        "compat.machine.none_available",
        "compat.cpu.pinned_rejected",
        "compat.cpu.none_available",
        "compat.devices.gpu_fallback",
        "compat.devices.gpu_missing",
        "compat.devices.nic_fallback",
        "compat.devices.nic_missing",
        "compat.devices.display_fallback",
        "compat.devices.display_missing",
        "compat.devices.usb_missing_for_assist",
        "compat.preflight.memory_exceeds_total",
        "compat.preflight.memory_pressure",
        "compat.preflight.memory_below_guest_min",
        "compat.preflight.vcpu_below_guest_min",
        "compat.preflight.vcpu_overcommit",
        "compat.preflight.kvm_permission_denied",
        "compat.preflight.whpx_disabled",
    ] {
        required_keys.insert(solver_key.to_string());
    }

    let t_es = Translator::new(AppLanguage::Es);
    let t_en = Translator::new(AppLanguage::En);

    for key in &required_keys {
        let es = t_es.t(key);
        let en = t_en.t(key);
        assert_ne!(es, key.as_str(), "Missing Spanish translation for '{key}'");
        assert_ne!(en, key.as_str(), "Missing English translation for '{key}'");
        assert!(!es.trim().is_empty());
        assert!(!en.trim().is_empty());
    }
}

#[test]
fn localize_and_deduplicate_diagnostics_collapses_redundant_kb_and_solver_entries() {
    let t_es = Translator::new(AppLanguage::Es);
    let diags = vec![
        CompatDiagnostic {
            code: "KB-001".into(),
            severity: DiagnosticSeverity::Adaptation,
            confidence: ConfidenceTier::Confirmed,
            summary_key: "compat.kb001.summary".into(),
            detail: "RAW ENGLISH AcceleratorLacksSmm { rule_id: Some(\"KB-001\") }".into(),
            action: None,
        },
        CompatDiagnostic {
            code: "COMPAT-FW-SECBOOT-DEGRADED".into(),
            severity: DiagnosticSeverity::Adaptation,
            confidence: ConfidenceTier::Confirmed,
            summary_key: "compat.firmware.secboot_degraded".into(),
            detail: "RAW ENGLISH secboot degraded".into(),
            action: None,
        },
        CompatDiagnostic {
            code: "KB-002".into(),
            severity: DiagnosticSeverity::Adaptation,
            confidence: ConfidenceTier::Confirmed,
            summary_key: "compat.kb002.summary".into(),
            detail: "RAW ENGLISH QemuMissingTpmDevice".into(),
            action: None,
        },
        CompatDiagnostic {
            code: "COMPAT-TPM-DEGRADED".into(),
            severity: DiagnosticSeverity::Adaptation,
            confidence: ConfidenceTier::Confirmed,
            summary_key: "compat.tpm.degraded".into(),
            detail: "RAW ENGLISH SwtpmBinaryMissing".into(),
            action: None,
        },
    ];

    assert!(
        !localize_diagnostic(&diags[0], &t_es).contains("AcceleratorLacksSmm"),
        "Localized diagnostic must never expose raw Rust Debug output"
    );

    let deduped = deduplicated_diagnostic_messages(&diags, &t_es);
    assert_eq!(
        deduped.len(),
        2,
        "Redundant KB-001/secboot and KB-002/tpm pairs must collapse to 2 concise bullets"
    );
}

#[test]
fn recovery_trial_can_commit_only_when_running() {
    use std::path::PathBuf;

    use rustq_core::{
        AcceleratorKind, Architecture, BootOrder, DiskFormat, FirmwareMode, GuestOsProfile,
        NetworkConfig, QemuTuningConfig, Resolution, SecurityConfig, VmSpec,
    };

    use crate::app::{ActiveRecoveryTrial, RecoveryTrialState};

    let spec = VmSpec {
        id: "test-vm".into(),
        name: "Test VM".into(),
        architecture: Architecture::X86_64,
        cpu_cores: 2,
        memory_mib: 2048,
        disk_path: PathBuf::from("disk.qcow2"),
        disk_format: DiskFormat::Qcow2,
        disk_size_gib: 20,
        iso_path: None,
        accelerator: AcceleratorKind::Auto,
        guest_resolution: Resolution::new(1280, 720),
        auto_guest_resolution: true,
        clipboard_sharing: true,
        extra_disks: Vec::new(),
        firmware: FirmwareMode::Uefi,
        boot_order: BootOrder::DiskThenIso,
        network: NetworkConfig::default(),
        qemu_tuning: QemuTuningConfig::default(),
        security: SecurityConfig::default(),
        guest_os: GuestOsProfile::Generic,
    };

    let mut trial = ActiveRecoveryTrial {
        vm_id: "test-vm".into(),
        candidate_label: "Switch CPU model: Westmere".into(),
        candidate_spec: spec,
        state: RecoveryTrialState::Starting,
    };
    assert!(
        !trial.can_commit(),
        "Starting trial must not be committable"
    );

    trial.state = RecoveryTrialState::Running;
    assert!(trial.can_commit(), "Running trial must be committable");

    trial.state = RecoveryTrialState::Failed;
    assert!(!trial.can_commit(), "Failed trial must not be committable");
}

#[test]
fn short_os_label_translates_generic_and_avoids_assuming_win11_without_iso() {
    use rustq_compat::{DetectedIsoOs, IsoFacts, IsoInspectionConfidence};
    use rustq_core::GuestOsProfile;

    use super::short_os_label;

    let t_es = Translator::new(AppLanguage::Es);
    let t_en = Translator::new(AppLanguage::En);

    assert_eq!(
        short_os_label(GuestOsProfile::Generic, None, &t_es),
        "Personalizado"
    );
    assert_eq!(
        short_os_label(GuestOsProfile::Generic, None, &t_en),
        "Custom"
    );
    assert_eq!(
        short_os_label(GuestOsProfile::Windows11, None, &t_es),
        "Windows"
    );
    assert_eq!(
        short_os_label(GuestOsProfile::Windows10, None, &t_es),
        "Windows"
    );

    let win11_iso = IsoFacts {
        detected_os: DetectedIsoOs::Windows11 {
            build: Some(26200),
            image_name: Some("Windows 11 Home".to_string()),
        },
        confidence: IsoInspectionConfidence::Verified,
        ..IsoFacts::default()
    };
    assert_eq!(
        short_os_label(GuestOsProfile::Windows11, Some(&win11_iso), &t_es),
        "Windows 11"
    );
}

#[test]
fn hardware_security_capabilities_gates_tpm_and_secboot_by_host_and_qemu() {
    use std::collections::BTreeSet;
    use std::path::PathBuf;

    use rustq_compat::{
        AccelBits, BinaryFingerprint, DeviceBits, DisplayBits, FirmwareArtifact,
        FirmwareDeliveryBits, FirmwareMetaSource, ProbeCompleteness, QemuFacts, SemVer, SwtpmFacts,
        TpmBackendBits,
    };
    use rustq_core::{AcceleratorKind, Architecture, AssistMediaPolicy, GuestOsProfile};

    use super::hardware_security_capabilities;

    let t_es = Translator::new(AppLanguage::Es);

    let std_ovmf = FirmwareArtifact {
        id: "ovmf-std".to_string(),
        arch: Architecture::X86_64,
        code_path: PathBuf::from("/usr/share/OVMF/OVMF_CODE.fd"),
        vars_template_path: Some(PathBuf::from("/usr/share/OVMF/OVMF_VARS.fd")),
        secure_boot: false,
        requires_smm: false,
        enrolled_ms_keys: false,
        delivery_modes: FirmwareDeliveryBits::COMBINED_BIOS
            .union(FirmwareDeliveryBits::SPLIT_PFLASH),
        metadata_source: FirmwareMetaSource::QemuJsonDescriptor,
    };
    let sec_ovmf = FirmwareArtifact {
        id: "ovmf-secboot".to_string(),
        arch: Architecture::X86_64,
        code_path: PathBuf::from("/usr/share/OVMF/OVMF_CODE.secboot.fd"),
        vars_template_path: Some(PathBuf::from("/usr/share/OVMF/OVMF_VARS.ms.fd")),
        secure_boot: true,
        requires_smm: true,
        enrolled_ms_keys: true,
        delivery_modes: FirmwareDeliveryBits::SPLIT_PFLASH,
        metadata_source: FirmwareMetaSource::QemuJsonDescriptor,
    };

    // 1. Windows + WHPX without swtpm -> UEFI enabled, TPM & SecureBoot disabled
    let whpx_qemu = QemuFacts {
        fingerprint: BinaryFingerprint {
            path: PathBuf::from("qemu-system-x86_64.exe"),
            size_bytes: 1,
            mtime_unix_secs: 1,
        },
        version: SemVer::new(9, 2, 0),
        target_arch: Architecture::X86_64,
        completeness: ProbeCompleteness::Complete,
        accelerators: AccelBits::WHPX.union(AccelBits::TCG),
        machines: BTreeSet::new(),
        cpu_models: BTreeSet::new(),
        devices: DeviceBits::VIRTIO_VGA,
        tpm_backends: TpmBackendBits::EMPTY,
        displays: DisplayBits::GTK,
        firmwares: vec![std_ovmf.clone(), sec_ovmf.clone()],
        swtpm: None,
        has_chardev_qemu_vdagent: false,
    };
    let whpx_win11 = hardware_security_capabilities(
        &whpx_qemu,
        Architecture::X86_64,
        AcceleratorKind::Whpx,
        GuestOsProfile::Windows11,
        AssistMediaPolicy::Auto,
        &t_es,
    );
    assert!(whpx_win11.uefi_available);
    assert!(!whpx_win11.tpm_available);
    assert_eq!(whpx_win11.tpm_reason.as_deref(), Some("Asistencia Win11"));
    assert!(!whpx_win11.secure_boot_available);
    assert_eq!(
        whpx_win11.secure_boot_reason.as_deref(),
        Some("No soportado en WHPX")
    );

    let whpx_linux = hardware_security_capabilities(
        &whpx_qemu,
        Architecture::X86_64,
        AcceleratorKind::Whpx,
        GuestOsProfile::LinuxModern,
        AssistMediaPolicy::Auto,
        &t_es,
    );
    assert!(!whpx_linux.tpm_available);
    assert_eq!(
        whpx_linux.tpm_reason.as_deref(),
        Some("No disponible (sin swtpm)")
    );

    // 2. Linux + KVM with swtpm + SecureBoot OVMF -> UEFI, TPM, and SecureBoot all enabled
    let kvm_qemu = QemuFacts {
        devices: DeviceBits::VIRTIO_VGA.union(DeviceBits::TPM_CRB),
        tpm_backends: TpmBackendBits::EMULATOR,
        swtpm: Some(SwtpmFacts {
            binary_path: PathBuf::from("/usr/bin/swtpm"),
            version: Some(SemVer::new(0, 8, 0)),
        }),
        ..whpx_qemu
    };
    let kvm_caps = hardware_security_capabilities(
        &kvm_qemu,
        Architecture::X86_64,
        AcceleratorKind::Kvm,
        GuestOsProfile::Windows11,
        AssistMediaPolicy::Auto,
        &t_es,
    );
    assert!(kvm_caps.uefi_available);
    assert!(kvm_caps.tpm_available);
    assert!(kvm_caps.tpm_reason.is_none());
    assert!(kvm_caps.secure_boot_available);
    assert!(kvm_caps.secure_boot_reason.is_none());
}
