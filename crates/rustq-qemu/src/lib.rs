#![forbid(unsafe_code)]

pub mod command;
pub mod detector;
pub mod disk;
pub mod emit;
pub mod firmware;
pub mod firmware_meta;
pub mod iso_inspect;
pub mod probe;
pub mod qmp;
pub mod runner;
pub mod tpm;
pub mod version;
pub mod win11_assist;

pub use command::QemuCommandBuilder;
pub use detector::{BinaryProber, DefaultQemuDetector, ProcessBinaryProber};
pub use disk::QemuDiskManager;
pub use emit::{
    EmittedFirmwarePaths, emit_launch_plan, emit_launch_plan_full,
    emit_launch_plan_with_display_mode, emit_launch_plan_with_paths,
};
pub use firmware::OvmfLocator;
pub use firmware_meta::{discover_firmwares, parse_firmware_json, relocate_firmware_path};
pub use iso_inspect::DefaultIsoInspector;
pub use probe::{ProbeMetrics, ProcessQemuFactsProber};
pub use qmp::{QmpClient, allocate_vnc_port};
pub use runner::LocalVmProcessManager;
pub use tpm::{SwtpmLocator, SwtpmProcess};
pub use version::parse_qemu_version;
pub use win11_assist::{
    WIN11_ASSIST_ISO_FILENAME, WIN11_ASSIST_VOLUME_ID, build_single_file_iso9660,
    build_win11_autounattend_xml, ensure_win11_assist_iso, vm_win11_assist_iso_path,
};

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::Arc;

    use rustq_compat::facts::{
        AcceleratorAvailability, AcceleratorProbe, CpuFeatureBits, CpuTopology, CpuVendor,
    };
    use rustq_compat::{
        AccelBits, BinaryFingerprint, CompatEngine, CompatRequest, DefaultCompatEngine, DeviceBits,
        DisplayBits, FirmwareArtifact, FirmwareDeliveryBits, FirmwareMetaSource, FirmwarePlan,
        HostCpuFacts, HostFacts, HostMemoryFacts, HostOsInfo, IsaLevel, KvmAccessState,
        PlannedVmLauncher, PolicyMode, ProbeCompleteness, QemuFacts, SemVer, SwtpmFacts,
        TpmBackendBits, TriState,
    };
    use rustq_core::{
        AcceleratorKind, AppDirectories, AppSettings, Architecture, BootOrder, CpuModelPreset,
        DiskFormat, FirmwareMode, GuestOsProfile, HostCapabilities, NetworkConfig, NetworkMode,
        NicModel, PlatformProvider, PortForwardRule, PortProtocol, QemuDetectionReport,
        QemuDetector, QemuSource, QemuTuningConfig, Resolution, SecurityConfig, StorageMode,
        TpmModel, VmProcessManager, VmSpec, WhpxIrqchipMode,
    };
    use tempfile::tempdir;

    use super::*;

    struct FakePlatform {
        dirs: AppDirectories,
        well_known: Vec<PathBuf>,
        path_dirs: Vec<PathBuf>,
    }

    impl PlatformProvider for FakePlatform {
        fn directories(&self) -> &AppDirectories {
            &self.dirs
        }

        fn capabilities(&self) -> HostCapabilities {
            HostCapabilities {
                os_name: "TestOS".into(),
                arch: "x86_64".into(),
                logical_cpus: 8,
                total_memory_mib: Some(16_384),
                available_accelerators: vec![AcceleratorKind::Auto, AcceleratorKind::Tcg],
                cpu_model: Some("Test CPU".into()),
                hypervisor_note: None,
            }
        }

        fn executable_name(&self, stem: &str) -> String {
            format!("{stem}.exe")
        }

        fn well_known_qemu_dirs(&self) -> Vec<PathBuf> {
            self.well_known.clone()
        }

        fn system_path_dirs(&self) -> Vec<PathBuf> {
            self.path_dirs.clone()
        }
    }

    struct FakeProber {
        version: Option<String>,
    }

    impl BinaryProber for FakeProber {
        fn probe_version(&self, _executable: &Path) -> Option<String> {
            self.version.clone()
        }
    }

    fn create_fake_binaries(dir: &Path) {
        fs::create_dir_all(dir).expect("mkdir");
        fs::write(dir.join("qemu-system-x86_64.exe"), b"fake").expect("write sys");
        fs::write(dir.join("qemu-img.exe"), b"fake").expect("write img");
    }

    fn sample_spec() -> VmSpec {
        VmSpec {
            id: "debian-lab".into(),
            name: "Debian Lab".into(),
            architecture: Architecture::X86_64,
            cpu_cores: 4,
            memory_mib: 4096,
            disk_path: PathBuf::from("data/machines/debian-lab/disk.qcow2"),
            disk_format: DiskFormat::Qcow2,
            disk_size_gib: 32,
            iso_path: Some(PathBuf::from("debian-12.iso")),
            accelerator: AcceleratorKind::Whpx,
            guest_resolution: Resolution::new(1920, 1080),
            auto_guest_resolution: true,
            clipboard_sharing: true,
            extra_disks: Vec::new(),
            firmware: FirmwareMode::Bios,
            boot_order: BootOrder::DiskThenIso,
            network: NetworkConfig::default(),
            qemu_tuning: QemuTuningConfig::default(),
            security: SecurityConfig::default(),
            guest_os: GuestOsProfile::default(),
        }
    }

    fn sample_linux_host() -> HostFacts {
        HostFacts {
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
                brand_string: Some("Test Intel CPU".into()),
            },
            memory: HostMemoryFacts {
                total_mib: Some(16_384),
                available_mib: Some(12_000),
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

    fn sample_windows_hybrid_host() -> HostFacts {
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
                features: CpuFeatureBits::SSE4_2,
                logical_cpus: 16,
                brand_string: Some("13th Gen Intel Core i7-13620H".into()),
            },
            memory: HostMemoryFacts {
                total_mib: Some(16_384),
                available_mib: Some(10_000),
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

    fn sample_qemu_facts(
        arch: Architecture,
        accels: AccelBits,
        firmwares: Vec<FirmwareArtifact>,
        with_tpm: bool,
    ) -> QemuFacts {
        QemuFacts {
            fingerprint: BinaryFingerprint {
                path: PathBuf::from(format!("/usr/bin/{}", arch.qemu_binary_stem())),
                size_bytes: 10_000_000,
                mtime_unix_secs: 1_700_000_000,
            },
            version: SemVer::new(9, 2, 0),
            target_arch: arch,
            completeness: ProbeCompleteness::Complete,
            accelerators: accels,
            machines: BTreeSet::from(["q35".to_string(), "pc".to_string(), "virt".to_string()]),
            cpu_models: BTreeSet::from([
                "host".to_string(),
                "max".to_string(),
                "Westmere".to_string(),
                "cortex-a72".to_string(),
            ]),
            devices: DeviceBits::VIRTIO_VGA
                .union(DeviceBits::VIRTIO_GPU_PCI)
                .union(DeviceBits::VIRTIO_NET_PCI)
                .union(DeviceBits::E1000)
                .union(DeviceBits::TPM_CRB)
                .union(DeviceBits::TPM_TIS)
                .union(DeviceBits::TPM_TIS_DEVICE)
                .union(DeviceBits::QEMU_XHCI)
                .union(DeviceBits::USB_TABLET)
                .union(DeviceBits::USB_KBD),
            tpm_backends: if with_tpm {
                TpmBackendBits::EMULATOR
            } else {
                TpmBackendBits::EMPTY
            },
            displays: DisplayBits::GTK.union(DisplayBits::SDL),
            firmwares,
            swtpm: if with_tpm {
                Some(SwtpmFacts {
                    binary_path: PathBuf::from("/usr/bin/swtpm"),
                    version: Some(SemVer::new(0, 8, 1)),
                })
            } else {
                None
            },
            has_chardev_qemu_vdagent: false,
        }
    }

    #[test]
    fn parses_standard_qemu_version_output() {
        let out = "QEMU emulator version 9.2.0 (v9.2.0-12066-gabc)\nCopyright (c) 2003-2024";
        assert_eq!(parse_qemu_version(out), Some("9.2.0".to_string()));
    }

    #[test]
    fn detector_prioritizes_manual_over_portable_and_system() {
        let temp = tempdir().expect("tempdir");
        let manual = temp.path().join("manual");
        let portable = temp.path().join("portable");
        let system = temp.path().join("system");

        create_fake_binaries(&manual);
        create_fake_binaries(&portable);
        create_fake_binaries(&system);

        let platform = Arc::new(FakePlatform {
            dirs: AppDirectories {
                mode: StorageMode::Portable,
                config_dir: temp.path().to_path_buf(),
                data_dir: temp.path().to_path_buf(),
                machines_dir: temp.path().join("machines"),
                isos_dir: temp.path().join("isos"),
                runtime_dir: portable,
                settings_file: temp.path().join("settings.toml"),
            },
            well_known: vec![system],
            path_dirs: vec![],
        });

        let detector = DefaultQemuDetector::with_prober(
            platform,
            Arc::new(FakeProber {
                version: Some("9.2.0".into()),
            }),
        );

        let settings = AppSettings {
            manual_qemu_path: Some(manual.clone()),
            ..Default::default()
        };

        match detector.detect(&settings) {
            QemuDetectionReport::Found(inst) => {
                assert_eq!(inst.source, QemuSource::Manual);
                assert_eq!(inst.root_dir, manual);
                assert_eq!(inst.version, "9.2.0");
            }
            QemuDetectionReport::Missing { .. } => panic!("expected manual QEMU installation"),
        }
    }

    #[test]
    fn detector_returns_missing_when_qemu_img_is_absent() {
        let temp = tempdir().expect("tempdir");
        let broken = temp.path().join("broken");
        fs::create_dir_all(&broken).expect("mkdir");
        fs::write(broken.join("qemu-system-x86_64.exe"), b"fake").expect("write sys only");

        let platform = Arc::new(FakePlatform {
            dirs: AppDirectories {
                mode: StorageMode::Portable,
                config_dir: temp.path().to_path_buf(),
                data_dir: temp.path().to_path_buf(),
                machines_dir: temp.path().join("machines"),
                isos_dir: temp.path().join("isos"),
                runtime_dir: broken,
                settings_file: temp.path().join("settings.toml"),
            },
            well_known: vec![],
            path_dirs: vec![],
        });

        let detector = DefaultQemuDetector::with_prober(
            platform,
            Arc::new(FakeProber {
                version: Some("9.2.0".into()),
            }),
        );

        let settings = AppSettings::default();
        assert!(matches!(
            detector.detect(&settings),
            QemuDetectionReport::Missing { .. }
        ));
    }

    #[test]
    fn emits_valid_qemu_run_and_disk_commands() {
        let spec = sample_spec();
        let host = sample_windows_hybrid_host();
        let qemu = sample_qemu_facts(
            Architecture::X86_64,
            AccelBits::WHPX.union(AccelBits::TCG),
            Vec::new(),
            false,
        );
        let engine = DefaultCompatEngine::new();
        let resolution = engine.resolve(&CompatRequest {
            host: &host,
            qemu: &qemu,
            spec: &spec,
            iso_facts: None,
            policy: PolicyMode::Automatic,
        });

        let args = emit_launch_plan(&resolution.plan, None, None);
        assert!(args.contains(&"-machine".to_string()));
        assert!(args.contains(&"q35".to_string()));
        assert!(args.contains(&"-accel".to_string()));
        assert!(args.contains(&"whpx".to_string()));
        assert!(args.contains(&"4096M".to_string()));
        assert!(args.contains(&"-vga".to_string()));
        assert!(args.contains(&"none".to_string()));
        assert!(args.contains(&"virtio-vga,edid=on,xres=1920,yres=1080".to_string()));
        assert!(args.contains(&"-display".to_string()));
        assert!(args.iter().any(|a| a.contains("zoom-to-fit=on")));
        assert!(args.contains(&"qemu-xhci".to_string()));
        assert!(args.contains(&"usb-tablet".to_string()));
        assert!(args.contains(&"usb-kbd".to_string()));
        assert!(args.contains(&"-cdrom".to_string()));
        assert!(args.contains(&"-netdev".to_string()));
        assert!(args.contains(&"user,id=net0".to_string()));
        assert!(args.contains(&"e1000,netdev=net0".to_string()));

        let disk_args =
            QemuCommandBuilder::build_create_disk_args(Path::new("disk.qcow2"), "qcow2", 40);
        assert_eq!(
            disk_args,
            vec!["create", "-f", "qcow2", "disk.qcow2", "40G"]
        );
    }

    #[test]
    fn emits_uefi_pflash_boot_order_and_port_forwarding_args_with_per_vm_nvram() {
        let mut spec = sample_spec();
        spec.accelerator = AcceleratorKind::Kvm;
        spec.firmware = FirmwareMode::Uefi;
        spec.boot_order = BootOrder::BootMenu;
        spec.network = NetworkConfig {
            mode: NetworkMode::UserNat,
            model: NicModel::VirtioNet,
            port_forwards: vec![
                PortForwardRule {
                    protocol: PortProtocol::Tcp,
                    host_port: 2222,
                    guest_port: 22,
                    label: "SSH".into(),
                },
                PortForwardRule {
                    protocol: PortProtocol::Udp,
                    host_port: 5353,
                    guest_port: 53,
                    label: "DNS".into(),
                },
            ],
        };

        let host = sample_linux_host();
        let qemu = sample_qemu_facts(
            Architecture::X86_64,
            AccelBits::KVM.union(AccelBits::TCG),
            vec![FirmwareArtifact {
                id: "ovmf-std".into(),
                arch: Architecture::X86_64,
                code_path: PathBuf::from("/fw/OVMF_CODE.fd"),
                vars_template_path: Some(PathBuf::from("/fw/OVMF_VARS_TEMPLATE.fd")),
                secure_boot: false,
                requires_smm: false,
                enrolled_ms_keys: false,
                delivery_modes: FirmwareDeliveryBits::SPLIT_PFLASH
                    .union(FirmwareDeliveryBits::COMBINED_BIOS),
                metadata_source: FirmwareMetaSource::QemuJsonDescriptor,
            }],
            false,
        );

        let engine = DefaultCompatEngine::new();
        let resolution = engine.resolve(&CompatRequest {
            host: &host,
            qemu: &qemu,
            spec: &spec,
            iso_facts: None,
            policy: PolicyMode::Automatic,
        });

        let per_vm_nvram = Path::new("/vms/debian-lab/ovmf-vars.fd");
        let args = emit_launch_plan_with_paths(
            &resolution.plan,
            None,
            None,
            EmittedFirmwarePaths {
                combined_bios_path: None,
                nvram_path: Some(per_vm_nvram),
                ..Default::default()
            },
        );

        assert!(
            args.contains(&"if=pflash,format=raw,readonly=on,file=/fw/OVMF_CODE.fd".to_string())
        );
        assert!(
            args.contains(&"if=pflash,format=raw,file=/vms/debian-lab/ovmf-vars.fd".to_string())
        );
        assert!(
            !args.iter().any(|a| a.contains("/fw/OVMF_VARS_TEMPLATE.fd")),
            "emitter must use the per-VM writable NVRAM copy rather than the global template"
        );
        assert!(args.contains(&"order=dc,menu=on".to_string()));
        assert!(
            args.contains(&"user,id=net0,hostfwd=tcp::2222-:22,hostfwd=udp::5353-:53".to_string())
        );
        assert!(args.contains(&"virtio-net-pci,netdev=net0".to_string()));
    }

    #[test]
    fn emits_isolated_network_args() {
        let mut spec = sample_spec();
        spec.accelerator = AcceleratorKind::Tcg;
        spec.network.mode = NetworkMode::Isolated;

        let host = sample_linux_host();
        let qemu = sample_qemu_facts(Architecture::X86_64, AccelBits::TCG, Vec::new(), false);
        let engine = DefaultCompatEngine::new();
        let resolution = engine.resolve(&CompatRequest {
            host: &host,
            qemu: &qemu,
            spec: &spec,
            iso_facts: None,
            policy: PolicyMode::Automatic,
        });

        let args = emit_launch_plan(&resolution.plan, None, None);
        assert!(args.contains(&"-nic".to_string()));
        assert!(args.contains(&"none".to_string()));
        assert!(!args.contains(&"-netdev".to_string()));
    }

    #[test]
    fn locates_ovmf_in_qemu_share_dir_and_copies_nvram() {
        let temp = tempdir().expect("tempdir");
        let share = temp.path().join("share");
        fs::create_dir_all(&share).expect("mkdir share");
        let code = share.join("edk2-x86_64-code.fd");
        let vars = share.join("edk2-i386-vars.fd");
        fs::write(&code, b"code").expect("write code");
        fs::write(&vars, b"vars-template").expect("write vars");

        let found =
            OvmfLocator::locate(Some(temp.path()), Architecture::X86_64).expect("should find ovmf");
        assert_eq!(found.code_path, code);
        assert_eq!(found.vars_template_path, Some(vars.clone()));

        let vm_dir = temp.path().join("vm-01");
        let copied = OvmfLocator::prepare_vm_nvram(&vm_dir, &vars).expect("copy nvram");
        assert_eq!(copied, vm_dir.join("ovmf-vars.fd"));
        assert_eq!(fs::read(&copied).expect("read nvram"), b"vars-template");
    }

    #[test]
    fn emits_aarch64_gpu_and_usb_input_args() {
        let mut spec = sample_spec();
        spec.id = "arm-lab".into();
        spec.name = "ARM Lab".into();
        spec.architecture = Architecture::Aarch64;
        spec.accelerator = AcceleratorKind::Tcg;
        spec.iso_path = None;
        spec.guest_resolution = Resolution::new(1280, 720);

        let host = sample_linux_host();
        let qemu = sample_qemu_facts(Architecture::Aarch64, AccelBits::TCG, Vec::new(), false);
        let engine = DefaultCompatEngine::new();
        let resolution = engine.resolve(&CompatRequest {
            host: &host,
            qemu: &qemu,
            spec: &spec,
            iso_facts: None,
            policy: PolicyMode::Automatic,
        });

        let args = emit_launch_plan(&resolution.plan, None, None);
        assert!(args.contains(&"virt".to_string()));
        assert!(args.contains(&"virtio-gpu-pci,edid=on,xres=1280,yres=720".to_string()));
        assert!(args.contains(&"qemu-xhci".to_string()));
        assert!(args.contains(&"usb-tablet".to_string()));
        assert!(args.contains(&"usb-kbd".to_string()));
    }

    #[test]
    fn process_manager_generates_command_preview_via_planned_launcher() {
        let temp = tempdir().expect("tempdir");
        let platform = Arc::new(FakePlatform {
            dirs: AppDirectories {
                mode: StorageMode::Portable,
                config_dir: temp.path().to_path_buf(),
                data_dir: temp.path().to_path_buf(),
                machines_dir: temp.path().join("machines"),
                isos_dir: temp.path().join("isos"),
                runtime_dir: temp.path().join("runtime"),
                settings_file: temp.path().join("settings.toml"),
            },
            well_known: vec![],
            path_dirs: vec![],
        });
        let manager = LocalVmProcessManager::new(platform);
        let mut spec = sample_spec();
        spec.id = "ubuntu-dev".into();
        spec.name = "Ubuntu Dev".into();
        spec.iso_path = None;

        let preview = manager
            .command_preview(None, &spec, AcceleratorKind::Tcg)
            .expect("preview");
        assert!(preview.starts_with("qemu-system-x86_64.exe "));
        assert!(preview.contains("\"Ubuntu Dev\""));
        assert!(preview.contains("-accel tcg"));

        // PlannedVmLauncher::preview_plan uses per-VM NVRAM path without writing to disk.
        let host = sample_linux_host();
        let qemu = sample_qemu_facts(
            Architecture::X86_64,
            AccelBits::KVM.union(AccelBits::TCG),
            vec![FirmwareArtifact {
                id: "ovmf-std".into(),
                arch: Architecture::X86_64,
                code_path: PathBuf::from("/fw/OVMF_CODE.fd"),
                vars_template_path: Some(PathBuf::from("/fw/OVMF_VARS_TEMPLATE.fd")),
                secure_boot: false,
                requires_smm: false,
                enrolled_ms_keys: false,
                delivery_modes: FirmwareDeliveryBits::SPLIT_PFLASH
                    .union(FirmwareDeliveryBits::COMBINED_BIOS),
                metadata_source: FirmwareMetaSource::QemuJsonDescriptor,
            }],
            false,
        );
        spec.accelerator = AcceleratorKind::Kvm;
        spec.firmware = FirmwareMode::Uefi;
        spec.disk_path = temp.path().join("machines/ubuntu-dev/disk.qcow2");
        let resolution = DefaultCompatEngine::new().resolve(&CompatRequest {
            host: &host,
            qemu: &qemu,
            spec: &spec,
            iso_facts: None,
            policy: PolicyMode::Automatic,
        });
        let planned_preview = manager
            .preview_plan(None, &resolution.plan)
            .expect("planned preview");
        assert!(planned_preview.contains("ovmf-vars.fd"));
        assert!(!planned_preview.contains("OVMF_VARS_TEMPLATE.fd"));
    }

    #[test]
    fn emits_qmp_and_extra_disk_arguments() {
        let mut spec = sample_spec();
        spec.id = "lab-qmp".into();
        spec.name = "Lab QMP".into();
        spec.iso_path = None;
        spec.extra_disks = vec![rustq_core::ExtraDiskSpec {
            path: PathBuf::from("data/machines/lab-qmp/data-1.qcow2"),
            format: DiskFormat::Qcow2,
            size_gib: 20,
        }];

        let host = sample_windows_hybrid_host();
        let qemu = sample_qemu_facts(
            Architecture::X86_64,
            AccelBits::WHPX.union(AccelBits::TCG),
            Vec::new(),
            false,
        );
        let resolution = DefaultCompatEngine::new().resolve(&CompatRequest {
            host: &host,
            qemu: &qemu,
            spec: &spec,
            iso_facts: None,
            policy: PolicyMode::Automatic,
        });

        let args = emit_launch_plan(&resolution.plan, Some(4444), None);

        assert!(args.iter().any(|a| a.contains("data-1.qcow2")));
        assert!(args.contains(&"-qmp".to_string()));
        assert!(args.contains(&"tcp:127.0.0.1:4444,server=on,wait=off".to_string()));
    }

    #[test]
    #[ignore = "requires a real QEMU installation on the host machine"]
    fn real_host_qemu_probe_smoke_test() {
        let prober = ProcessBinaryProber;
        let version = prober.probe_version(Path::new("qemu-system-x86_64"));
        assert!(version.is_some(), "expected qemu-system-x86_64 on PATH");
    }

    #[test]
    fn hybrid_intel_cpu_on_whpx_applies_safe_cpu_irqchip_hyperv_and_extra_args() {
        let mut spec = sample_spec();
        spec.qemu_tuning = QemuTuningConfig {
            cpu_model: CpuModelPreset::Auto,
            whpx_irqchip: WhpxIrqchipMode::Auto,
            hyperv_enlightenments: true,
            extra_args: vec!["-rtc".into(), "base=localtime".into(), "-no-reboot".into()],
        };

        let host = sample_windows_hybrid_host();
        let qemu = sample_qemu_facts(
            Architecture::X86_64,
            AccelBits::WHPX.union(AccelBits::TCG),
            Vec::new(),
            false,
        );
        let engine = DefaultCompatEngine::new();

        let res = engine.resolve(&CompatRequest {
            host: &host,
            qemu: &qemu,
            spec: &spec,
            iso_facts: None,
            policy: PolicyMode::Automatic,
        });
        let args = emit_launch_plan(&res.plan, None, None);

        assert!(args.contains(&"whpx".to_string()));
        assert!(!args.contains(&"whpx,kernel-irqchip=off".to_string()));
        let cpu_idx = args
            .iter()
            .position(|a| a == "-cpu")
            .expect("expected -cpu argument");
        let cpu_val = &args[cpu_idx + 1];
        assert!(cpu_val.starts_with("Westmere,"));
        for token in [
            "-svm",
            "-vmx",
            "-tsc-deadline",
            "-arat",
            "hv_relaxed",
            "hv_vapic",
            "hv_spinlocks=0x1fff",
        ] {
            assert!(
                cpu_val.split(',').any(|part| part == token),
                "expected CPU token '{token}' in '{cpu_val}'"
            );
        }
        assert!(args.contains(&"-rtc".to_string()));
        assert!(args.contains(&"base=localtime".to_string()));
        assert!(args.contains(&"-no-reboot".to_string()));

        // Explicit legacy fallback still emits kernel-irqchip=off.
        let mut legacy_spec = spec.clone();
        legacy_spec.qemu_tuning.whpx_irqchip = WhpxIrqchipMode::Off;
        let legacy_res = engine.resolve(&CompatRequest {
            host: &host,
            qemu: &qemu,
            spec: &legacy_spec,
            iso_facts: None,
            policy: PolicyMode::Automatic,
        });
        let legacy_args = emit_launch_plan(&legacy_res.plan, None, None);
        assert!(legacy_args.contains(&"whpx,kernel-irqchip=off".to_string()));
    }

    #[test]
    fn whpx_uefi_uses_combined_bios_instead_of_split_pflash() {
        let temp = tempdir().expect("tempdir");
        let code = temp.path().join("edk2-x86_64-code.fd");
        let vars = temp.path().join("edk2-i386-vars.fd");
        fs::write(&code, b"CODE_BLOB").expect("write code");
        fs::write(&vars, b"VARS_BLOB").expect("write vars");

        let vm_dir = temp.path().join("win11-vm");
        let combined = OvmfLocator::prepare_whpx_combined_bios(&vm_dir, &code, Some(&vars))
            .expect("combine bios");
        assert_eq!(combined, vm_dir.join("ovmf-whpx.fd"));
        assert_eq!(
            fs::read(&combined).expect("read combined"),
            b"VARS_BLOBCODE_BLOB"
        );

        let mut spec = sample_spec();
        spec.firmware = FirmwareMode::Uefi;
        spec.disk_path = vm_dir.join("disk.qcow2");

        let host = sample_windows_hybrid_host();
        let qemu = sample_qemu_facts(
            Architecture::X86_64,
            AccelBits::WHPX.union(AccelBits::TCG),
            vec![FirmwareArtifact {
                id: "ovmf-std".into(),
                arch: Architecture::X86_64,
                code_path: code,
                vars_template_path: Some(vars),
                secure_boot: false,
                requires_smm: false,
                enrolled_ms_keys: false,
                delivery_modes: FirmwareDeliveryBits::SPLIT_PFLASH
                    .union(FirmwareDeliveryBits::COMBINED_BIOS),
                metadata_source: FirmwareMetaSource::QemuJsonDescriptor,
            }],
            false,
        );
        let resolution = DefaultCompatEngine::new().resolve(&CompatRequest {
            host: &host,
            qemu: &qemu,
            spec: &spec,
            iso_facts: None,
            policy: PolicyMode::Automatic,
        });
        assert!(matches!(
            resolution.plan.firmware,
            FirmwarePlan::CombinedBios { .. }
        ));

        let args = emit_launch_plan_with_paths(
            &resolution.plan,
            None,
            None,
            EmittedFirmwarePaths {
                combined_bios_path: Some(combined.as_path()),
                nvram_path: None,
                ..Default::default()
            },
        );

        assert!(args.contains(&"-bios".to_string()));
        assert!(args.contains(&combined.display().to_string()));
        assert!(!args.iter().any(|a| a.contains("if=pflash")));
    }

    #[test]
    fn emits_secure_boot_smm_and_tpm2_arguments_for_kvm_whpx_and_aarch64() {
        let mut spec = sample_spec();
        spec.firmware = FirmwareMode::Uefi;
        spec.accelerator = AcceleratorKind::Kvm;
        spec.security = SecurityConfig {
            secure_boot: true,
            tpm_enabled: true,
            tpm_model: TpmModel::Crb,
            ..Default::default()
        };

        let sec_fw = FirmwareArtifact {
            id: "ovmf-secboot".into(),
            arch: Architecture::X86_64,
            code_path: PathBuf::from("/fw/OVMF_CODE_4M.secboot.fd"),
            vars_template_path: Some(PathBuf::from("/fw/OVMF_VARS_4M.ms.fd")),
            secure_boot: true,
            requires_smm: true,
            enrolled_ms_keys: true,
            delivery_modes: FirmwareDeliveryBits::SPLIT_PFLASH
                .union(FirmwareDeliveryBits::COMBINED_BIOS),
            metadata_source: FirmwareMetaSource::QemuJsonDescriptor,
        };

        let engine = DefaultCompatEngine::new();
        let sock = Path::new("/vms/win11/tpm2/swtpm.sock");
        let vars = Path::new("/vms/win11/ovmf-secboot-vars.fd");

        let kvm_res = engine.resolve(&CompatRequest {
            host: &sample_linux_host(),
            qemu: &sample_qemu_facts(
                Architecture::X86_64,
                AccelBits::KVM.union(AccelBits::TCG),
                vec![sec_fw.clone()],
                true,
            ),
            spec: &spec,
            iso_facts: None,
            policy: PolicyMode::Automatic,
        });
        let kvm_args = emit_launch_plan_with_paths(
            &kvm_res.plan,
            None,
            Some(sock),
            EmittedFirmwarePaths {
                combined_bios_path: None,
                nvram_path: Some(vars),
                ..Default::default()
            },
        );

        assert!(kvm_args.contains(&"q35,smm=on".to_string()));
        assert!(kvm_args.contains(&"driver=cfi.pflash01,property=secure,value=on".to_string()));
        assert!(kvm_args.contains(&"ICH9-LPC.disable_s3=1".to_string()));
        assert!(kvm_args.contains(&"socket,id=chrtpm,path=/vms/win11/tpm2/swtpm.sock".to_string()));
        assert!(kvm_args.contains(&"emulator,id=tpm0,chardev=chrtpm".to_string()));
        assert!(kvm_args.contains(&"tpm-crb,tpmdev=tpm0".to_string()));

        // Under WHPX, Secure Boot avoids smm=on and split pflash while still attaching TPM 2.0 when available.
        let mut whpx_spec = spec.clone();
        whpx_spec.accelerator = AcceleratorKind::Whpx;
        let std_fw = FirmwareArtifact {
            id: "ovmf-std".into(),
            arch: Architecture::X86_64,
            code_path: PathBuf::from("/fw/OVMF_CODE_4M.fd"),
            vars_template_path: Some(PathBuf::from("/fw/OVMF_VARS_4M.fd")),
            secure_boot: false,
            requires_smm: false,
            enrolled_ms_keys: false,
            delivery_modes: FirmwareDeliveryBits::SPLIT_PFLASH
                .union(FirmwareDeliveryBits::COMBINED_BIOS),
            metadata_source: FirmwareMetaSource::QemuJsonDescriptor,
        };
        let whpx_res = engine.resolve(&CompatRequest {
            host: &sample_windows_hybrid_host(),
            qemu: &sample_qemu_facts(
                Architecture::X86_64,
                AccelBits::WHPX.union(AccelBits::TCG),
                vec![sec_fw, std_fw],
                true,
            ),
            spec: &whpx_spec,
            iso_facts: None,
            policy: PolicyMode::Automatic,
        });
        let whpx_args = emit_launch_plan_with_paths(
            &whpx_res.plan,
            None,
            Some(sock),
            EmittedFirmwarePaths {
                combined_bios_path: Some(Path::new("/vms/win11/ovmf-whpx-secboot.fd")),
                nvram_path: None,
                ..Default::default()
            },
        );

        assert!(whpx_args.contains(&"q35".to_string()));
        assert!(!whpx_args.contains(&"q35,smm=on".to_string()));
        assert!(whpx_args.contains(&"-bios".to_string()));
        assert!(whpx_args.contains(&"tpm-crb,tpmdev=tpm0".to_string()));

        // AArch64 maps TPM 2.0 to tpm-tis-device.
        let mut arm_spec = spec;
        arm_spec.architecture = Architecture::Aarch64;
        arm_spec.accelerator = AcceleratorKind::Tcg;
        let arm_fw = FirmwareArtifact {
            id: "edk2-aarch64".into(),
            arch: Architecture::Aarch64,
            code_path: PathBuf::from("/fw/edk2-aarch64-code.fd"),
            vars_template_path: Some(PathBuf::from("/fw/edk2-arm-vars.fd")),
            secure_boot: false,
            requires_smm: false,
            enrolled_ms_keys: false,
            delivery_modes: FirmwareDeliveryBits::SPLIT_PFLASH
                .union(FirmwareDeliveryBits::COMBINED_BIOS),
            metadata_source: FirmwareMetaSource::QemuJsonDescriptor,
        };
        let arm_res = engine.resolve(&CompatRequest {
            host: &sample_linux_host(),
            qemu: &sample_qemu_facts(Architecture::Aarch64, AccelBits::TCG, vec![arm_fw], true),
            spec: &arm_spec,
            iso_facts: None,
            policy: PolicyMode::Automatic,
        });
        let arm_args = emit_launch_plan_with_paths(
            &arm_res.plan,
            None,
            Some(sock),
            EmittedFirmwarePaths {
                combined_bios_path: None,
                nvram_path: Some(vars),
                ..Default::default()
            },
        );
        assert!(arm_args.contains(&"tpm-tis-device,tpmdev=tpm0".to_string()));
    }

    #[test]
    fn locates_secure_boot_ovmf_and_swtpm_binary() {
        let temp = tempdir().expect("tempdir");
        let share = temp.path().join("share");
        fs::create_dir_all(&share).expect("mkdir share");
        let std_code = share.join("edk2-x86_64-code.fd");
        let sec_code = share.join("edk2-x86_64-secure-code.fd");
        let ms_vars = share.join("OVMF_VARS_4M.ms.fd");
        fs::write(&std_code, b"std").expect("write std");
        fs::write(&sec_code, b"sec").expect("write sec");
        fs::write(&ms_vars, b"ms-vars").expect("write vars");

        let found = OvmfLocator::locate_for_security(Some(temp.path()), Architecture::X86_64, true)
            .expect("secure ovmf");
        assert_eq!(found.code_path, sec_code);
        assert_eq!(found.vars_template_path, Some(ms_vars));

        let swtpm_bin = temp.path().join("swtpm.exe");
        fs::write(&swtpm_bin, b"fake-swtpm").expect("write swtpm");
        let located = SwtpmLocator::locate(Some(temp.path()), &[], &[], "swtpm.exe");
        assert_eq!(located, Some(swtpm_bin));

        let swtpm_args = SwtpmProcess::build_args(
            Path::new("/vms/win11/tpm2"),
            Path::new("/vms/win11/tpm2/swtpm.sock"),
        );
        assert!(swtpm_args.contains(&"--tpm2".to_string()));
        assert!(swtpm_args.contains(&"dir=/vms/win11/tpm2".to_string()));
        assert!(swtpm_args.contains(&"type=unixio,path=/vms/win11/tpm2/swtpm.sock".to_string()));
    }

    #[test]
    fn ovmf_locator_discovers_firmware_in_parent_prefix_share_dir() {
        let temp = tempdir().expect("tempdir");
        let bin_dir = temp.path().join("bin");
        let share_qemu = temp.path().join("share").join("qemu");
        fs::create_dir_all(&bin_dir).expect("mkdir bin");
        fs::create_dir_all(&share_qemu).expect("mkdir share/qemu");
        let code = share_qemu.join("edk2-aarch64-code.fd");
        let vars = share_qemu.join("edk2-arm-vars.fd");
        fs::write(&code, b"code").expect("write code");
        fs::write(&vars, b"vars").expect("write vars");

        let found = OvmfLocator::locate(Some(&bin_dir), Architecture::Aarch64)
            .expect("should locate aarch64 firmware via parent share/qemu");
        assert_eq!(found.code_path, code);
        assert_eq!(found.vars_template_path.as_deref(), Some(vars.as_path()));
    }

    #[test]
    fn emit_launch_plan_full_handles_vnc_port_correctly() {
        let spec = sample_spec();
        let res = DefaultCompatEngine::new().resolve(&CompatRequest {
            host: &sample_linux_host(),
            qemu: &sample_qemu_facts(Architecture::X86_64, AccelBits::TCG, Vec::new(), false),
            spec: &spec,
            iso_facts: None,
            policy: PolicyMode::Automatic,
        });

        let args_with_vnc = emit_launch_plan_full(
            &res.plan,
            None,
            Some(5942),
            None,
            EmittedFirmwarePaths::default(),
        );
        let vnc_idx = args_with_vnc
            .iter()
            .position(|a| a == "-vnc")
            .expect("expected -vnc flag");
        assert_eq!(
            args_with_vnc.get(vnc_idx + 1).map(String::as_str),
            Some("127.0.0.1:42,share=force-shared")
        );

        let args_without_vnc =
            emit_launch_plan_full(&res.plan, None, None, None, EmittedFirmwarePaths::default());
        assert!(!args_without_vnc.iter().any(|a| a == "-vnc"));

        let args_below_base = emit_launch_plan_full(
            &res.plan,
            None,
            Some(5899),
            None,
            EmittedFirmwarePaths::default(),
        );
        assert!(!args_below_base.iter().any(|a| a == "-vnc"));
    }

    #[test]
    fn allocate_vnc_port_returns_loopback_port_at_or_above_5900() {
        let port = allocate_vnc_port().expect("should allocate ephemeral VNC port");
        assert!(
            port >= 5900,
            "expected VNC TCP port >= 5900 for QEMU display offset, got {port}"
        );
    }

    #[test]
    fn emit_display_mode_embedded_with_vnc_uses_display_none() {
        let spec = sample_spec();
        let res = DefaultCompatEngine::new().resolve(&CompatRequest {
            host: &sample_linux_host(),
            qemu: &sample_qemu_facts(Architecture::X86_64, AccelBits::TCG, Vec::new(), false),
            spec: &spec,
            iso_facts: None,
            policy: PolicyMode::Automatic,
        });

        let args = emit_launch_plan_with_display_mode(
            &res.plan,
            None,
            Some(5905),
            None,
            EmittedFirmwarePaths::default(),
            rustq_core::DisplayWindowMode::Embedded,
        );
        let disp_idx = args
            .iter()
            .position(|a| a == "-display")
            .expect("expected -display flag");
        let disp_val = args
            .get(disp_idx + 1)
            .map(String::as_str)
            .expect("expected -display value");
        assert_eq!(disp_val, "none");
        assert!(!disp_val.contains("sdl"));
        assert!(!disp_val.contains("gtk"));
        assert!(!disp_val.contains("cocoa"));

        let vnc_idx = args
            .iter()
            .position(|a| a == "-vnc")
            .expect("expected -vnc flag");
        assert_eq!(
            args.get(vnc_idx + 1).map(String::as_str),
            Some("127.0.0.1:5,share=force-shared")
        );
    }

    #[test]
    fn emit_display_mode_external_with_vnc_keeps_native_display_backend() {
        let spec = sample_spec();
        let res = DefaultCompatEngine::new().resolve(&CompatRequest {
            host: &sample_linux_host(),
            qemu: &sample_qemu_facts(Architecture::X86_64, AccelBits::TCG, Vec::new(), false),
            spec: &spec,
            iso_facts: None,
            policy: PolicyMode::Automatic,
        });

        let args = emit_launch_plan_with_display_mode(
            &res.plan,
            None,
            Some(5905),
            None,
            EmittedFirmwarePaths::default(),
            rustq_core::DisplayWindowMode::ExternalQemu,
        );
        let expected_display = res
            .plan
            .devices
            .display_backend
            .qemu_arg(res.plan.devices.zoom_to_fit);
        let disp_idx = args
            .iter()
            .position(|a| a == "-display")
            .expect("expected -display flag");
        assert_eq!(
            args.get(disp_idx + 1).map(String::as_str),
            Some(expected_display.as_str())
        );
        assert_ne!(expected_display, "none");

        let vnc_idx = args
            .iter()
            .position(|a| a == "-vnc")
            .expect("expected -vnc flag");
        assert_eq!(
            args.get(vnc_idx + 1).map(String::as_str),
            Some("127.0.0.1:5,share=force-shared")
        );
    }

    #[test]
    fn emit_display_mode_embedded_without_vnc_keeps_native_display_backend() {
        let spec = sample_spec();
        let res = DefaultCompatEngine::new().resolve(&CompatRequest {
            host: &sample_linux_host(),
            qemu: &sample_qemu_facts(Architecture::X86_64, AccelBits::TCG, Vec::new(), false),
            spec: &spec,
            iso_facts: None,
            policy: PolicyMode::Automatic,
        });

        let args = emit_launch_plan_with_display_mode(
            &res.plan,
            None,
            None,
            None,
            EmittedFirmwarePaths::default(),
            rustq_core::DisplayWindowMode::Embedded,
        );
        let expected_display = res
            .plan
            .devices
            .display_backend
            .qemu_arg(res.plan.devices.zoom_to_fit);
        let disp_idx = args
            .iter()
            .position(|a| a == "-display")
            .expect("expected -display flag");
        assert_eq!(
            args.get(disp_idx + 1).map(String::as_str),
            Some(expected_display.as_str())
        );
        assert!(!args.iter().any(|a| a == "-vnc"));
    }

    #[test]
    fn preview_plan_excludes_vnc_flag() {
        let temp = tempdir().expect("tempdir");
        let platform = Arc::new(FakePlatform {
            dirs: AppDirectories {
                mode: StorageMode::Portable,
                config_dir: temp.path().to_path_buf(),
                data_dir: temp.path().to_path_buf(),
                machines_dir: temp.path().join("machines"),
                isos_dir: temp.path().join("isos"),
                runtime_dir: temp.path().join("runtime"),
                settings_file: temp.path().join("settings.toml"),
            },
            well_known: vec![],
            path_dirs: vec![],
        });
        let manager = LocalVmProcessManager::new(platform);
        let spec = sample_spec();
        let res = DefaultCompatEngine::new().resolve(&CompatRequest {
            host: &sample_linux_host(),
            qemu: &sample_qemu_facts(Architecture::X86_64, AccelBits::TCG, Vec::new(), false),
            spec: &spec,
            iso_facts: None,
            policy: PolicyMode::Automatic,
        });

        let preview = manager
            .preview_plan(None, &res.plan)
            .expect("preview should succeed");
        assert!(!preview.contains("-vnc"));
    }
}
