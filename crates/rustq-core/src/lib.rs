#![forbid(unsafe_code)]

pub mod domain;
pub mod error;
pub mod ports;
pub mod settings;

pub use domain::{
    AcceleratorKind, AppDirectories, AppLanguage, Architecture, AssistMediaPolicy, BootOrder,
    CpuModelPreset, CreateVmRequest, DiskFormat, DiskInfo, DisplayWindowMode, ExtraDiskSpec,
    FirmwareMode, GUEST_RESOLUTION_PRESETS, GuestOsProfile, HostCapabilities, IsoCatalogEntry,
    IsoDownloadStage, IsoImageEntry, IsoImageOrigin, IsoStorageLocation, NetworkConfig,
    NetworkMode, NicModel, OvmfFirmwarePaths, PortForwardRule, PortProtocol, QemuDetectionReport,
    QemuInstallation, QemuSource, QemuTuningConfig, Resolution, RuntimeInstallLocation,
    RuntimeInstallPlan, RuntimeInstallStage, SecurityConfig, StorageMode, ThemeMode, TpmModel,
    VmPreset, VmPresetValues, VmProcessInfo, VmRunState, VmSnapshot, VmSpec, VmStatus,
    WINDOW_RESOLUTION_PRESETS, WhpxIrqchipMode, format_bytes_human, slugify_vm_id, split_qemu_args,
};
pub use error::{CoreError, CoreResult};
pub use ports::{
    AppServices, DiskManager, IsoImageManager, MachineCatalog, PlatformProvider, QemuDetector,
    RuntimeManager, SettingsRepository, VmProcessManager,
};
pub use settings::AppSettings;

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    #[test]
    fn default_settings_are_valid() {
        let settings = AppSettings::default();
        assert!(settings.validate().is_ok());
        assert_ne!(settings.window_resolution, settings.guest_resolution);
    }

    #[test]
    fn settings_reject_invalid_cpu_and_memory() {
        let settings = AppSettings {
            default_cpu_cores: 0,
            ..Default::default()
        };
        assert!(settings.validate().is_err());

        let settings = AppSettings {
            default_memory_mib: 128,
            ..Default::default()
        };
        assert!(settings.validate().is_err());
    }

    #[test]
    fn settings_reject_too_small_window_resolution() {
        let settings = AppSettings {
            window_resolution: Resolution::new(400, 300),
            ..Default::default()
        };
        assert!(settings.validate().is_err());
    }

    #[test]
    fn settings_reject_empty_manual_qemu_path() {
        let settings = AppSettings {
            manual_qemu_path: Some(PathBuf::new()),
            ..Default::default()
        };
        assert!(settings.validate().is_err());
    }

    #[test]
    fn vm_spec_validation_works() {
        let spec = VmSpec {
            id: "vm-01".into(),
            name: "Debian 12 Lab".into(),
            architecture: Architecture::X86_64,
            cpu_cores: 4,
            memory_mib: 4096,
            disk_path: PathBuf::from("data/machines/vm-01/disk.qcow2"),
            disk_format: DiskFormat::Qcow2,
            disk_size_gib: 32,
            iso_path: None,
            accelerator: AcceleratorKind::Auto,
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
        };
        assert!(spec.validate().is_ok());

        let mut bad_secboot = spec.clone();
        bad_secboot.security.secure_boot = true;
        assert!(bad_secboot.validate().is_err());

        bad_secboot.firmware = FirmwareMode::Uefi;
        bad_secboot.security.tpm_enabled = true;
        assert!(bad_secboot.validate().is_ok());
        assert_eq!(TpmModel::Crb.qemu_device(Architecture::X86_64), "tpm-crb");
        assert_eq!(TpmModel::Tis.qemu_device(Architecture::X86_64), "tpm-tis");
        assert_eq!(
            TpmModel::Crb.qemu_device(Architecture::Aarch64),
            "tpm-tis-device"
        );

        let mut bad = spec.clone();
        bad.name = "   ".into();
        assert!(bad.validate().is_err());

        let mut traversal = spec;
        traversal.id = "../escape".into();
        assert!(traversal.validate().is_err());
    }

    #[test]
    fn slugify_and_create_vm_request_build_clean_spec() {
        assert_eq!(slugify_vm_id("Debian 12 Server!"), "debian-12-server");
        assert_eq!(slugify_vm_id("   "), "vm");

        let req = CreateVmRequest {
            name: "Windows 11 Lab".into(),
            architecture: Architecture::X86_64,
            cpu_cores: 4,
            memory_mib: 8192,
            disk_format: DiskFormat::Qcow2,
            disk_size_gib: 64,
            iso_path: None,
            accelerator: AcceleratorKind::Auto,
            guest_resolution: Resolution::new(1920, 1080),
            auto_guest_resolution: true,
            storage_dir: PathBuf::from("data/machines"),
            firmware: FirmwareMode::Uefi,
            boot_order: BootOrder::DiskThenIso,
            network: NetworkConfig::default(),
            security: SecurityConfig::default(),
            guest_os: GuestOsProfile::Windows11,
        };

        let spec = req.into_spec().expect("valid request");
        assert_eq!(spec.id, "windows-11-lab");
        assert_eq!(spec.firmware, FirmwareMode::Uefi);
        assert_eq!(spec.guest_os, GuestOsProfile::Windows11);
        assert_eq!(
            spec.disk_path,
            PathBuf::from("data/machines/windows-11-lab/disk.qcow2")
        );
    }

    #[test]
    fn network_config_validates_port_forwards_and_rejects_duplicates() {
        let valid = NetworkConfig {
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
                    host_port: 2222,
                    guest_port: 22,
                    label: "UDP same port ok".into(),
                },
            ],
        };
        assert!(valid.validate().is_ok());

        let duplicate = NetworkConfig {
            mode: NetworkMode::UserNat,
            model: NicModel::E1000,
            port_forwards: vec![
                PortForwardRule {
                    protocol: PortProtocol::Tcp,
                    host_port: 8080,
                    guest_port: 80,
                    label: "HTTP".into(),
                },
                PortForwardRule {
                    protocol: PortProtocol::Tcp,
                    host_port: 8080,
                    guest_port: 8000,
                    label: "Duplicate TCP".into(),
                },
            ],
        };
        assert!(duplicate.validate().is_err());

        let zero_port = NetworkConfig {
            mode: NetworkMode::UserNat,
            model: NicModel::E1000,
            port_forwards: vec![PortForwardRule {
                protocol: PortProtocol::Tcp,
                host_port: 0,
                guest_port: 22,
                label: "Invalid".into(),
            }],
        };
        assert!(zero_port.validate().is_err());
    }

    #[test]
    fn vm_presets_clamp_to_host_capabilities() {
        let win = VmPreset::Windows.defaults_for_host(2, Some(4));
        assert_eq!(win.cpu_cores, 2);
        assert_eq!(win.memory_mib, 4096);
        assert_eq!(win.firmware, FirmwareMode::Uefi);

        let desktop = VmPreset::LinuxDesktop.defaults_for_host(16, Some(32));
        assert_eq!(desktop.cpu_cores, 4);
        assert_eq!(desktop.memory_mib, 4096);
        assert_eq!(desktop.nic_model, NicModel::VirtioNet);
    }

    #[test]
    fn accelerator_auto_resolves_to_best_host_backend() {
        assert_eq!(
            AcceleratorKind::Auto.resolve(&[
                AcceleratorKind::Auto,
                AcceleratorKind::Whpx,
                AcceleratorKind::Tcg
            ]),
            AcceleratorKind::Whpx
        );
        assert_eq!(
            AcceleratorKind::Auto.resolve(&[AcceleratorKind::Auto, AcceleratorKind::Tcg]),
            AcceleratorKind::Tcg
        );
        assert_eq!(
            AcceleratorKind::Tcg.resolve(&[AcceleratorKind::Whpx, AcceleratorKind::Tcg]),
            AcceleratorKind::Tcg
        );
    }

    #[test]
    fn host_capabilities_compute_adaptive_cpu_and_ram_presets() {
        let caps_16 = HostCapabilities {
            os_name: "Windows".into(),
            arch: "x86_64".into(),
            logical_cpus: 16,
            total_memory_mib: Some(16_384),
            available_accelerators: vec![AcceleratorKind::Whpx],
            cpu_model: None,
            hypervisor_note: None,
        };
        assert_eq!(caps_16.total_memory_gib(), Some(16));
        assert_eq!(caps_16.cpu_presets(), vec![1, 2, 4, 6, 8, 12, 16]);
        assert_eq!(caps_16.ram_presets_gib(), vec![1, 2, 4, 8, 12, 16]);

        let caps_4 = HostCapabilities {
            os_name: "Linux".into(),
            arch: "x86_64".into(),
            logical_cpus: 4,
            total_memory_mib: Some(32_768),
            available_accelerators: vec![AcceleratorKind::Kvm],
            cpu_model: None,
            hypervisor_note: None,
        };
        assert_eq!(caps_4.cpu_presets(), vec![1, 2, 3, 4]);
        assert_eq!(caps_4.ram_presets_gib(), vec![1, 2, 4, 8, 16, 24, 32]);
        assert_eq!(caps_4.default_architecture(), Architecture::X86_64);

        let caps_arm = HostCapabilities {
            os_name: "macOS".into(),
            arch: "aarch64".into(),
            logical_cpus: 8,
            total_memory_mib: Some(16_384),
            available_accelerators: vec![AcceleratorKind::Hvf, AcceleratorKind::Tcg],
            cpu_model: Some("Apple M2".into()),
            hypervisor_note: None,
        };
        assert_eq!(caps_arm.default_architecture(), Architecture::Aarch64);
    }

    #[test]
    fn split_qemu_args_handles_quoted_arguments() {
        assert_eq!(
            split_qemu_args(r#"-rtc base=localtime -name "Win 11 Lab" -no-reboot"#),
            vec![
                "-rtc",
                "base=localtime",
                "-name",
                "Win 11 Lab",
                "-no-reboot"
            ]
        );
    }

    #[test]
    fn legacy_toml_without_auto_guest_resolution_defaults_to_true() {
        let legacy_settings = r#"
language = "es"
theme = "dark"
vm_storage_dir = "machines"
auto_detect_qemu = true
default_cpu_cores = 4
default_memory_mib = 4096
default_disk_size_gib = 40
default_disk_format = "qcow2"
preferred_accelerator = "auto"

[window_resolution]
width = 1280
height = 800

[guest_resolution]
width = 1440
height = 900
"#;
        let settings: AppSettings =
            toml::from_str(legacy_settings).expect("legacy settings.toml must deserialize");
        assert!(settings.auto_guest_resolution);
        assert_eq!(settings.guest_resolution, Resolution::new(1440, 900));

        let legacy_vm = r#"
id = "legacy-vm"
name = "Legacy VM"
architecture = "x86_64"
cpu_cores = 2
memory_mib = 2048
disk_path = "disk.qcow2"
disk_format = "qcow2"
disk_size_gib = 20
accelerator = "auto"

[guest_resolution]
width = 1280
height = 720
"#;
        let spec: VmSpec = toml::from_str(legacy_vm).expect("legacy vm.toml must deserialize");
        assert!(spec.auto_guest_resolution);
        assert!(spec.clipboard_sharing);
        assert_eq!(spec.guest_resolution, Resolution::new(1280, 720));
    }
}
