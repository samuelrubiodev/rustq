use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

use rustq_compat::facts::{
    AcceleratorAvailability, AcceleratorProbe, CpuFeatureBits, CpuTopology, CpuVendor,
};
use rustq_compat::{
    AccelBits, BinaryFingerprint, CompatEngine, CompatRequest, DefaultCompatEngine, DeviceBits,
    DisplayBits, FirmwareMetaSource, HostCpuFacts, HostFacts, HostMemoryFacts, HostOsInfo,
    IsaLevel, KvmAccessState, PolicyMode, ProbeCompleteness, QemuFacts, SemVer, TpmBackendBits,
};
use rustq_core::{
    AcceleratorKind, Architecture, BootOrder, CpuModelPreset, DiskFormat, FirmwareMode,
    GuestOsProfile, NetworkConfig, QemuTuningConfig, Resolution, SecurityConfig, VmSpec,
    WhpxIrqchipMode,
};
use rustq_qemu::firmware_meta::parse_firmware_json;
use rustq_qemu::probe::{
    CACHE_FILE_NAME, compute_fingerprint, parse_accelerators, parse_chardev_qemu_vdagent,
    parse_cpu_models, parse_devices, parse_displays, parse_machines, parse_tpm_backends,
};
use rustq_qemu::{ProcessQemuFactsProber, emit_launch_plan};
use tempfile::tempdir;

#[test]
fn v10_portable_json_firmware_relocation_and_metadata() {
    let dir = tempdir().expect("tempdir");
    let root = dir.path();
    let fw_dir = root.join("share").join("firmware");
    let qemu_share = root.join("share").join("qemu");
    fs::create_dir_all(&fw_dir).expect("mkdir firmware");
    fs::create_dir_all(&qemu_share).expect("mkdir qemu share");

    let code_file = qemu_share.join("edk2-x86_64-secure-code.fd");
    let vars_file = qemu_share.join("edk2-i386-vars.fd");
    fs::write(&code_file, b"fake-code").expect("write code");
    fs::write(&vars_file, b"fake-vars").expect("write vars");

    let json_path = fw_dir.join("50-edk2-x86_64-secure.json");
    fs::write(
        &json_path,
        r#"{
  "description": "UEFI firmware for x86_64, with Secure Boot and SMM",
  "interface-types": ["uefi"],
  "mapping": {
    "device": "flash",
    "executable": {
      "filename": "/mingw64/share/qemu/edk2-x86_64-secure-code.fd",
      "format": "raw"
    },
    "nvram-template": {
      "filename": "/mingw64/share/qemu/edk2-i386-vars.fd",
      "format": "raw"
    }
  },
  "targets": [
    {
      "architecture": "x86_64",
      "machines": ["pc-q35-*"]
    }
  ],
  "features": ["acpi-s3", "requires-smm", "secure-boot", "verbose-dynamic"]
}"#,
    )
    .expect("write json");

    let artifact = parse_firmware_json(&json_path, Some(root), Architecture::X86_64)
        .expect("firmware descriptor must parse and relocate");

    assert_eq!(artifact.code_path, code_file);
    assert_eq!(artifact.vars_template_path, Some(vars_file));
    assert!(artifact.secure_boot);
    assert!(artifact.requires_smm);
    assert_eq!(
        artifact.metadata_source,
        FirmwareMetaSource::QemuJsonDescriptor
    );
}

#[test]
fn v10_qemu_help_parsers_handle_cpu_flags_cutoff_and_windows_tpm_invalid_option() {
    let cpu_help = r#"Available CPUs:
  Westmere           Westmere E56xx/L56xx/X56xx (Nehalem-C)
  Skylake-Client     Intel Core Processor (Skylake)
  Haswell            Intel Core Processor (Haswell)
  host               KVM processor with all supported host features
  max                Enables all features supported by the accelerator

Recognized CPUID flags:
  sse4.2 popcnt avx avx2 aes fma
"#;
    let models = parse_cpu_models(cpu_help, "", true);
    assert!(models.contains("Westmere"));
    assert!(models.contains("Skylake-Client"));
    assert!(models.contains("Haswell"));
    assert!(models.contains("host"));
    assert!(models.contains("max"));
    assert!(
        !models.contains("sse4.2"),
        "CPUID flags must never leak into cpu_models"
    );
    assert!(!models.contains("avx2"));

    let (win_tpm, probe_ok) = parse_tpm_backends(
        "",
        "qemu-system-x86_64.exe: -tpmdev: invalid option\n",
        false,
    );
    assert_eq!(win_tpm, TpmBackendBits::EMPTY);
    assert!(
        probe_ok,
        "invalid option on -tpmdev help must NOT degrade ProbeCompleteness to crash"
    );

    let (posix_tpm, posix_ok) = parse_tpm_backends(
        "Supported TPM types (choose only one):\n    passthrough   Passthrough TPM backend driver\n    emulator      TPM emulator backend driver\n",
        "",
        true,
    );
    assert!(posix_ok);
    assert!(posix_tpm.contains(TpmBackendBits::EMULATOR));
    assert!(posix_tpm.contains(TpmBackendBits::PASSTHROUGH));

    let accels = parse_accelerators(
        "Accelerators supported in QEMU binary:\nwhpx\ntcg\n",
        "",
        true,
    );
    assert!(accels.contains(AccelBits::WHPX));
    assert!(accels.contains(AccelBits::TCG));
    assert!(!accels.contains(AccelBits::KVM));

    let machines = parse_machines(
        "Supported machines are:\nq35                  Standard PC (Q35 + ICH9, 2009)\npc                   Standard PC (i440FX + PIIX, 1996)\n",
        "",
        true,
    );
    assert!(machines.contains("q35"));
    assert!(machines.contains("pc"));

    let devices = parse_devices(
        "name \"virtio-vga\", bus PCI\nname \"tpm-crb\", bus System\nname \"e1000\", bus PCI, desc \"Intel Gigabit\"\n",
        "",
        true,
    );
    assert!(devices.contains(DeviceBits::VIRTIO_VGA));
    assert!(devices.contains(DeviceBits::TPM_CRB));
    assert!(devices.contains(DeviceBits::E1000));

    let displays = parse_displays(
        "Available display backend types:\nnone\ngtk\nsdl\n",
        "",
        true,
    );
    assert!(displays.contains(DisplayBits::GTK));
    assert!(displays.contains(DisplayBits::SDL));
    assert!(displays.contains(DisplayBits::NONE));
    assert!(!displays.contains(DisplayBits::COCOA));

    assert!(parse_chardev_qemu_vdagent(
        "Available chardev backend types:\n  ringbuf\n  qemu-vdagent\n  socket\n",
        "",
        true,
    ));
    assert!(!parse_chardev_qemu_vdagent(
        "Available chardev backend types:\n  ringbuf\n  socket\n",
        "",
        true,
    ));
    assert!(!parse_chardev_qemu_vdagent("qemu-vdagent\n", "", false));
    assert!(parse_chardev_qemu_vdagent("", "  qemu-vdagent\n", true));

    let serial_dev = parse_devices("name \"virtio-serial-pci\", bus PCI\n", "", true);
    assert!(serial_dev.contains(DeviceBits::VIRTIO_SERIAL_PCI));
}

#[test]
fn v6_fingerprint_cache_hit_and_invalidation_on_size_change() {
    let dir = tempdir().expect("tempdir");
    let fake_bin = dir.path().join("fake-qemu");
    fs::write(&fake_bin, b"initial-binary-content").expect("write fake binary");

    let cache_dir = dir.path().join("cache");
    fs::create_dir_all(&cache_dir).expect("mkdir cache");

    let fp = compute_fingerprint(&fake_bin).expect("fingerprint");
    let seeded = QemuFacts {
        fingerprint: fp,
        version: SemVer::new(11, 1, 0),
        target_arch: Architecture::X86_64,
        completeness: ProbeCompleteness::Complete,
        accelerators: AccelBits::WHPX.union(AccelBits::TCG),
        machines: BTreeSet::from(["q35".to_string()]),
        cpu_models: BTreeSet::from(["Westmere".to_string()]),
        devices: DeviceBits::VIRTIO_VGA,
        tpm_backends: TpmBackendBits::EMPTY,
        displays: DisplayBits::GTK,
        firmwares: Vec::new(),
        swtpm: None,
        has_chardev_qemu_vdagent: false,
    };

    #[derive(serde::Serialize)]
    struct SeedCache {
        cache_schema_version: u32,
        entries: Vec<QemuFacts>,
    }
    let toml_str = toml::to_string_pretty(&SeedCache {
        cache_schema_version: 2,
        entries: vec![seeded],
    })
    .expect("serialize cache");
    fs::write(cache_dir.join(CACHE_FILE_NAME), toml_str).expect("write cache");

    let prober =
        ProcessQemuFactsProber::new(Some(cache_dir), Vec::new(), Vec::new(), "swtpm".to_string());

    let (loaded, metrics) = prober
        .probe_with_metrics(&fake_bin, Architecture::X86_64)
        .expect("cache hit must succeed without executing fake_bin");
    assert!(metrics.cache_hit);
    assert_eq!(loaded.version, SemVer::new(11, 1, 0));

    fs::write(&fake_bin, b"modified-binary-content-longer").expect("modify fake binary");
    let (_, metrics_after) = prober
        .probe_with_metrics(&fake_bin, Architecture::X86_64)
        .expect("probe after size change returns FallbackOnly instead of crashing");
    assert!(
        !metrics_after.cache_hit,
        "changing binary size_bytes must invalidate the fingerprint cache"
    );
}

#[test]
fn probe_cache_discards_schema_v1_and_forces_reprobe() {
    let dir = tempdir().expect("tempdir");
    let fake_bin = dir.path().join("fake-qemu");
    fs::write(&fake_bin, b"schema-v1-binary").expect("write fake binary");

    let cache_dir = dir.path().join("cache");
    fs::create_dir_all(&cache_dir).expect("mkdir cache");

    let fp = compute_fingerprint(&fake_bin).expect("fingerprint");
    let seeded = QemuFacts {
        fingerprint: fp,
        version: SemVer::new(9, 2, 0),
        target_arch: Architecture::X86_64,
        completeness: ProbeCompleteness::Complete,
        accelerators: AccelBits::TCG,
        machines: BTreeSet::from(["q35".to_string()]),
        cpu_models: BTreeSet::from(["max".to_string()]),
        devices: DeviceBits::VIRTIO_VGA,
        tpm_backends: TpmBackendBits::EMPTY,
        displays: DisplayBits::GTK,
        firmwares: Vec::new(),
        swtpm: None,
        has_chardev_qemu_vdagent: false,
    };

    #[derive(serde::Serialize)]
    struct SeedCache {
        cache_schema_version: u32,
        entries: Vec<QemuFacts>,
    }
    let toml_str = toml::to_string_pretty(&SeedCache {
        cache_schema_version: 1,
        entries: vec![seeded],
    })
    .expect("serialize cache");
    fs::write(cache_dir.join(CACHE_FILE_NAME), toml_str).expect("write cache");

    let prober =
        ProcessQemuFactsProber::new(Some(cache_dir), Vec::new(), Vec::new(), "swtpm".to_string());

    let (_, metrics) = prober
        .probe_with_metrics(&fake_bin, Architecture::X86_64)
        .expect("probe with stale schema v1 cache falls back to re-probing");
    assert!(
        !metrics.cache_hit,
        "cache_schema_version = 1 must be discarded and force re-probe"
    );
}

#[test]
fn v6_emit_launch_plan_deterministic_linux_kvm() {
    let host = HostFacts {
        os: HostOsInfo::Linux {
            kernel: Some(SemVer::new(6, 12, 0)),
            kvm_access: KvmAccessState::Accessible,
        },
        arch: Architecture::X86_64,
        cpu: HostCpuFacts {
            vendor: CpuVendor::Intel,
            topology: CpuTopology::Uniform {
                logical_cpus: 8,
                physical_cores: Some(4),
            },
            isa_level: IsaLevel::X86V3,
            features: CpuFeatureBits::SSE4_2,
            logical_cpus: 8,
            brand_string: None,
        },
        memory: HostMemoryFacts {
            total_mib: Some(16384),
            available_mib: Some(12000),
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
    };

    let qemu = QemuFacts {
        fingerprint: BinaryFingerprint {
            path: PathBuf::from("/usr/bin/qemu-system-x86_64"),
            size_bytes: 10_000_000,
            mtime_unix_secs: 1_700_000_000,
        },
        version: SemVer::new(9, 2, 0),
        target_arch: Architecture::X86_64,
        completeness: ProbeCompleteness::Complete,
        accelerators: AccelBits::KVM.union(AccelBits::TCG),
        machines: BTreeSet::from(["q35".to_string()]),
        cpu_models: BTreeSet::from(["host".to_string(), "max".to_string()]),
        devices: DeviceBits::VIRTIO_VGA
            .union(DeviceBits::VIRTIO_NET_PCI)
            .union(DeviceBits::E1000)
            .union(DeviceBits::QEMU_XHCI)
            .union(DeviceBits::USB_TABLET)
            .union(DeviceBits::USB_KBD),
        tpm_backends: TpmBackendBits::EMPTY,
        displays: DisplayBits::GTK,
        firmwares: Vec::new(),
        swtpm: None,
        has_chardev_qemu_vdagent: false,
    };

    let spec = VmSpec {
        id: "linux-lab".to_string(),
        name: "Linux Lab".to_string(),
        architecture: Architecture::X86_64,
        cpu_cores: 4,
        memory_mib: 4096,
        disk_path: PathBuf::from("disk.qcow2"),
        disk_format: DiskFormat::Qcow2,
        disk_size_gib: 32,
        iso_path: Some(PathBuf::from("debian.iso")),
        accelerator: AcceleratorKind::Kvm,
        guest_resolution: Resolution::new(1920, 1080),
        auto_guest_resolution: true,
        clipboard_sharing: true,
        extra_disks: Vec::new(),
        firmware: FirmwareMode::Bios,
        boot_order: BootOrder::DiskThenIso,
        network: NetworkConfig::default(),
        qemu_tuning: QemuTuningConfig {
            cpu_model: CpuModelPreset::Auto,
            whpx_irqchip: WhpxIrqchipMode::Auto,
            hyperv_enlightenments: false,
            extra_args: Vec::new(),
        },
        security: SecurityConfig::default(),
        guest_os: GuestOsProfile::LinuxModern,
    };

    let engine = DefaultCompatEngine::new();
    let res = engine.resolve(&CompatRequest {
        host: &host,
        qemu: &qemu,
        spec: &spec,
        iso_facts: None,
        policy: PolicyMode::Automatic,
    });

    let emitted = emit_launch_plan(&res.plan, Some(4444), None);
    let expected: Vec<String> = vec![
        "-name",
        "Linux Lab",
        "-machine",
        "q35",
        "-accel",
        "kvm",
        "-cpu",
        "host",
        "-smp",
        "4",
        "-m",
        "4096M",
        "-drive",
        "file=disk.qcow2,format=qcow2,if=virtio",
        "-cdrom",
        "debian.iso",
        "-boot",
        "order=dc",
        "-vga",
        "none",
        "-device",
        "virtio-vga,edid=on,xres=1920,yres=1080",
        "-display",
        "gtk,zoom-to-fit=on",
        "-device",
        "qemu-xhci",
        "-device",
        "usb-tablet",
        "-device",
        "usb-kbd",
        "-netdev",
        "user,id=net0",
        "-device",
        "e1000,netdev=net0",
        "-qmp",
        "tcp:127.0.0.1:4444,server=on,wait=off",
    ]
    .into_iter()
    .map(String::from)
    .collect();

    assert_eq!(emitted, expected);
}

#[test]
fn clipboard_vdagent_emission_respects_probe_and_spec_flag() {
    let host = HostFacts {
        os: HostOsInfo::Linux {
            kernel: Some(SemVer::new(6, 12, 0)),
            kvm_access: KvmAccessState::Accessible,
        },
        arch: Architecture::X86_64,
        cpu: HostCpuFacts {
            vendor: CpuVendor::Intel,
            topology: CpuTopology::Uniform {
                logical_cpus: 8,
                physical_cores: Some(4),
            },
            isa_level: IsaLevel::X86V3,
            features: CpuFeatureBits::SSE4_2,
            logical_cpus: 8,
            brand_string: None,
        },
        memory: HostMemoryFacts {
            total_mib: Some(16384),
            available_mib: Some(12000),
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
    };

    let qemu_with_vdagent = QemuFacts {
        fingerprint: BinaryFingerprint {
            path: PathBuf::from("/usr/bin/qemu-system-x86_64"),
            size_bytes: 10_000_000,
            mtime_unix_secs: 1_700_000_000,
        },
        version: SemVer::new(9, 2, 0),
        target_arch: Architecture::X86_64,
        completeness: ProbeCompleteness::Complete,
        accelerators: AccelBits::KVM.union(AccelBits::TCG),
        machines: BTreeSet::from(["q35".to_string()]),
        cpu_models: BTreeSet::from(["host".to_string(), "max".to_string()]),
        devices: DeviceBits::VIRTIO_VGA
            .union(DeviceBits::VIRTIO_NET_PCI)
            .union(DeviceBits::E1000)
            .union(DeviceBits::QEMU_XHCI)
            .union(DeviceBits::USB_TABLET)
            .union(DeviceBits::USB_KBD)
            .union(DeviceBits::VIRTIO_SERIAL_PCI),
        tpm_backends: TpmBackendBits::EMPTY,
        displays: DisplayBits::GTK,
        firmwares: Vec::new(),
        swtpm: None,
        has_chardev_qemu_vdagent: true,
    };

    let spec_on = VmSpec {
        id: "clip-vm".to_string(),
        name: "Clip VM".to_string(),
        architecture: Architecture::X86_64,
        cpu_cores: 4,
        memory_mib: 4096,
        disk_path: PathBuf::from("disk.qcow2"),
        disk_format: DiskFormat::Qcow2,
        disk_size_gib: 32,
        iso_path: None,
        accelerator: AcceleratorKind::Kvm,
        guest_resolution: Resolution::new(1920, 1080),
        auto_guest_resolution: true,
        clipboard_sharing: true,
        extra_disks: Vec::new(),
        firmware: FirmwareMode::Bios,
        boot_order: BootOrder::DiskThenIso,
        network: NetworkConfig::default(),
        qemu_tuning: QemuTuningConfig::default(),
        security: SecurityConfig::default(),
        guest_os: GuestOsProfile::LinuxModern,
    };

    let engine = DefaultCompatEngine::new();

    // 1. qemu-vdagent present + virtio-serial-pci + clipboard_sharing = true -> emitted once.
    let res_on = engine.resolve(&CompatRequest {
        host: &host,
        qemu: &qemu_with_vdagent,
        spec: &spec_on,
        iso_facts: None,
        policy: PolicyMode::Automatic,
    });
    let args_on = emit_launch_plan(&res_on.plan, None, None);
    let vdagent_count = args_on
        .iter()
        .filter(|a| a.as_str() == "qemu-vdagent,id=rustq_vdagent,name=vdagent,clipboard=on")
        .count();
    assert_eq!(vdagent_count, 1);
    assert!(args_on.iter().any(|a| a == "virtio-serial-pci"));
    assert!(args_on.iter().any(|a| {
        a == "virtserialport,chardev=rustq_vdagent,id=rustq_vdagent_port,name=com.redhat.spice.0"
    }));

    // 2. has_chardev_qemu_vdagent = false -> not emitted.
    let mut qemu_without_vdagent = qemu_with_vdagent.clone();
    qemu_without_vdagent.has_chardev_qemu_vdagent = false;
    let res_missing = engine.resolve(&CompatRequest {
        host: &host,
        qemu: &qemu_without_vdagent,
        spec: &spec_on,
        iso_facts: None,
        policy: PolicyMode::Automatic,
    });
    let args_missing = emit_launch_plan(&res_missing.plan, None, None);
    assert!(!args_missing.iter().any(|a| a.contains("rustq_vdagent")));
    assert!(!args_missing.iter().any(|a| a == "virtio-serial-pci"));

    // 3. clipboard_sharing = false -> not emitted even when QEMU supports qemu-vdagent.
    let mut spec_off = spec_on;
    spec_off.clipboard_sharing = false;
    let res_off = engine.resolve(&CompatRequest {
        host: &host,
        qemu: &qemu_with_vdagent,
        spec: &spec_off,
        iso_facts: None,
        policy: PolicyMode::Automatic,
    });
    let args_off = emit_launch_plan(&res_off.plan, None, None);
    assert!(!args_off.iter().any(|a| a.contains("rustq_vdagent")));
    assert!(!args_off.iter().any(|a| a == "virtio-serial-pci"));
}
