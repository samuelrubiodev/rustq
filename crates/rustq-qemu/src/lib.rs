pub mod command;
pub mod detector;
pub mod disk;
pub mod emit;
pub mod firmware;
pub mod firmware_meta;
pub mod probe;
pub mod qmp;
pub mod runner;
pub mod tpm;
pub mod version;

pub use command::QemuCommandBuilder;
pub use detector::{BinaryProber, DefaultQemuDetector, ProcessBinaryProber};
pub use disk::QemuDiskManager;
pub use emit::emit_launch_plan;
pub use firmware::OvmfLocator;
pub use firmware_meta::{discover_firmwares, parse_firmware_json, relocate_firmware_path};
pub use probe::{ProbeMetrics, ProcessQemuFactsProber};
pub use qmp::QmpClient;
pub use runner::LocalVmProcessManager;
pub use tpm::{SwtpmLocator, SwtpmProcess};
pub use version::parse_qemu_version;

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::Arc;

    use rustq_core::{
        AcceleratorKind, AppDirectories, AppSettings, Architecture, BootOrder, CpuModelPreset,
        DiskFormat, FirmwareMode, HostCapabilities, HostCpuProfile, NetworkConfig, NetworkMode,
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
                cpu_profile: HostCpuProfile::Generic,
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
            extra_disks: Vec::new(),
            firmware: FirmwareMode::Bios,
            boot_order: BootOrder::DiskThenIso,
            network: NetworkConfig::default(),
            qemu_tuning: QemuTuningConfig::default(),
            security: SecurityConfig::default(),
            guest_os: rustq_core::GuestOsProfile::default(),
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
    fn builds_valid_qemu_run_and_disk_commands() {
        let spec = sample_spec();

        let args =
            QemuCommandBuilder::build_run_args(&spec, AcceleratorKind::Whpx).expect("build args");
        assert!(args.contains(&"-machine".to_string()));
        assert!(args.contains(&"q35".to_string()));
        assert!(args.contains(&"-accel".to_string()));
        assert!(args.contains(&"whpx".to_string()));
        assert!(args.contains(&"4096M".to_string()));
        assert!(args.contains(&"-vga".to_string()));
        assert!(args.contains(&"none".to_string()));
        assert!(args.contains(&"virtio-vga,edid=on,xres=1920,yres=1080".to_string()));
        assert!(args.contains(&"-display".to_string()));
        #[cfg(target_os = "macos")]
        assert!(args.contains(&"cocoa".to_string()));
        #[cfg(not(target_os = "macos"))]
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
    fn builds_uefi_pflash_boot_order_and_port_forwarding_args() {
        let mut spec = sample_spec();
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

        let code = Path::new("/fw/OVMF_CODE.fd");
        let vars = Path::new("/vms/debian-lab/ovmf-vars.fd");
        let args = QemuCommandBuilder::build_run_args_full(
            &spec,
            AcceleratorKind::Kvm,
            None,
            Some((code, Some(vars))),
        )
        .expect("uefi + net args");

        assert!(
            args.contains(&"if=pflash,format=raw,readonly=on,file=/fw/OVMF_CODE.fd".to_string())
        );
        assert!(
            args.contains(&"if=pflash,format=raw,file=/vms/debian-lab/ovmf-vars.fd".to_string())
        );
        assert!(args.contains(&"order=dc,menu=on".to_string()));
        assert!(
            args.contains(&"user,id=net0,hostfwd=tcp::2222-:22,hostfwd=udp::5353-:53".to_string())
        );
        assert!(args.contains(&"virtio-net-pci,netdev=net0".to_string()));
    }

    #[test]
    fn builds_isolated_network_args() {
        let mut spec = sample_spec();
        spec.network.mode = NetworkMode::Isolated;

        let args =
            QemuCommandBuilder::build_run_args(&spec, AcceleratorKind::Tcg).expect("isolated");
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
    fn builds_aarch64_gpu_and_usb_input_args() {
        let mut spec = sample_spec();
        spec.id = "arm-lab".into();
        spec.name = "ARM Lab".into();
        spec.architecture = Architecture::Aarch64;
        spec.iso_path = None;
        spec.guest_resolution = Resolution::new(1280, 720);

        let args =
            QemuCommandBuilder::build_run_args(&spec, AcceleratorKind::Tcg).expect("arm args");
        assert!(args.contains(&"virt".to_string()));
        assert!(args.contains(&"virtio-gpu-pci,edid=on,xres=1280,yres=720".to_string()));
        assert!(args.contains(&"qemu-xhci".to_string()));
        assert!(args.contains(&"usb-tablet".to_string()));
        assert!(args.contains(&"usb-kbd".to_string()));
    }

    #[test]
    fn process_manager_generates_command_preview() {
        let temp = tempdir().expect("tempdir");
        let platform = Arc::new(FakePlatform {
            dirs: AppDirectories {
                mode: StorageMode::Portable,
                config_dir: temp.path().to_path_buf(),
                data_dir: temp.path().to_path_buf(),
                machines_dir: temp.path().join("machines"),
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
    }

    #[test]
    fn builds_qmp_and_extra_disk_arguments() {
        let mut spec = sample_spec();
        spec.id = "lab-qmp".into();
        spec.name = "Lab QMP".into();
        spec.iso_path = None;
        spec.extra_disks = vec![rustq_core::ExtraDiskSpec {
            path: PathBuf::from("data/machines/lab-qmp/data-1.qcow2"),
            format: DiskFormat::Qcow2,
            size_gib: 20,
        }];

        let args =
            QemuCommandBuilder::build_run_args_with_qmp(&spec, AcceleratorKind::Whpx, Some(4444))
                .expect("qmp args");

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

        let args = QemuCommandBuilder::build_run_args_for_host(
            &spec,
            AcceleratorKind::Whpx,
            HostCpuProfile::IntelHybrid,
            None,
            None,
        )
        .expect("build hybrid whpx args");

        assert!(args.contains(&"whpx".to_string()));
        assert!(!args.contains(&"whpx,kernel-irqchip=off".to_string()));

        // Explicit legacy fallback still emits kernel-irqchip=off.
        let mut legacy_spec = spec.clone();
        legacy_spec.qemu_tuning.whpx_irqchip = WhpxIrqchipMode::Off;
        let legacy_args = QemuCommandBuilder::build_run_args_for_host(
            &legacy_spec,
            AcceleratorKind::Whpx,
            HostCpuProfile::IntelHybrid,
            None,
            None,
        )
        .expect("build legacy whpx args");
        assert!(legacy_args.contains(&"whpx,kernel-irqchip=off".to_string()));
        assert!(args.contains(&"-cpu".to_string()));
        assert!(
            args.contains(
                &"Westmere,-svm,-vmx,-tsc-deadline,-arat,hv_relaxed,hv_vapic,hv_spinlocks=0x1fff"
                    .to_string()
            )
        );
        assert!(args.contains(&"-rtc".to_string()));
        assert!(args.contains(&"base=localtime".to_string()));
        assert!(args.contains(&"-no-reboot".to_string()));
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
        let args = QemuCommandBuilder::build_run_args_for_host(
            &spec,
            AcceleratorKind::Whpx,
            HostCpuProfile::IntelHybrid,
            None,
            Some((combined.as_path(), None)),
        )
        .expect("whpx uefi args");

        assert!(args.contains(&"-bios".to_string()));
        assert!(args.contains(&combined.display().to_string()));
        assert!(!args.iter().any(|a| a.contains("if=pflash")));
    }

    #[test]
    fn builds_secure_boot_smm_and_tpm2_arguments_for_kvm_and_whpx() {
        let mut spec = sample_spec();
        spec.firmware = FirmwareMode::Uefi;
        spec.security = SecurityConfig {
            secure_boot: true,
            tpm_enabled: true,
            tpm_model: TpmModel::Crb,
        };

        let code = Path::new("/fw/OVMF_CODE_4M.secboot.fd");
        let vars = Path::new("/vms/win11/ovmf-secboot-vars.fd");
        let sock = Path::new("/vms/win11/tpm2/swtpm.sock");

        let kvm_args = QemuCommandBuilder::build_run_args_with_options(
            &spec,
            AcceleratorKind::Kvm,
            HostCpuProfile::Generic,
            None,
            Some((code, Some(vars))),
            Some(sock),
        )
        .expect("kvm secboot + tpm2");

        assert!(kvm_args.contains(&"q35,smm=on".to_string()));
        assert!(kvm_args.contains(&"driver=cfi.pflash01,property=secure,value=on".to_string()));
        assert!(kvm_args.contains(&"ICH9-LPC.disable_s3=1".to_string()));
        assert!(kvm_args.contains(&"socket,id=chrtpm,path=/vms/win11/tpm2/swtpm.sock".to_string()));
        assert!(kvm_args.contains(&"emulator,id=tpm0,chardev=chrtpm".to_string()));
        assert!(kvm_args.contains(&"tpm-crb,tpmdev=tpm0".to_string()));

        // Under WHPX, Secure Boot avoids smm=on and split pflash while still attaching TPM 2.0.
        let whpx_args = QemuCommandBuilder::build_run_args_with_options(
            &spec,
            AcceleratorKind::Whpx,
            HostCpuProfile::IntelHybrid,
            None,
            Some((Path::new("/vms/win11/ovmf-whpx-secboot.fd"), None)),
            Some(sock),
        )
        .expect("whpx secboot + tpm2");

        assert!(whpx_args.contains(&"q35".to_string()));
        assert!(!whpx_args.contains(&"q35,smm=on".to_string()));
        assert!(whpx_args.contains(&"-bios".to_string()));
        assert!(whpx_args.contains(&"tpm-crb,tpmdev=tpm0".to_string()));

        // AArch64 maps TPM 2.0 to tpm-tis-device.
        let mut arm_spec = spec;
        arm_spec.architecture = Architecture::Aarch64;
        let arm_args = QemuCommandBuilder::build_run_args_with_options(
            &arm_spec,
            AcceleratorKind::Tcg,
            HostCpuProfile::Arm64,
            None,
            Some((code, Some(vars))),
            Some(sock),
        )
        .expect("arm tpm2");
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
}
