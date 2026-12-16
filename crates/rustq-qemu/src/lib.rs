pub mod command;
pub mod detector;
pub mod disk;
pub mod qmp;
pub mod runner;
pub mod version;

pub use command::QemuCommandBuilder;
pub use detector::{BinaryProber, DefaultQemuDetector, ProcessBinaryProber};
pub use disk::QemuDiskManager;
pub use qmp::QmpClient;
pub use runner::LocalVmProcessManager;
pub use version::parse_qemu_version;

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::Arc;

    use rustq_core::{
        AcceleratorKind, AppDirectories, AppSettings, Architecture, DiskFormat, HostCapabilities,
        PlatformProvider, QemuDetectionReport, QemuDetector, QemuSource, Resolution, StorageMode,
        VmProcessManager, VmSpec,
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
        let spec = VmSpec {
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
        };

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
        assert!(args.iter().any(|a| a.contains("zoom-to-fit=on")));
        assert!(args.contains(&"qemu-xhci".to_string()));
        assert!(args.contains(&"usb-tablet".to_string()));
        assert!(args.contains(&"usb-kbd".to_string()));
        assert!(args.contains(&"-cdrom".to_string()));
        assert!(args.contains(&"user,model=e1000".to_string()));

        let disk_args =
            QemuCommandBuilder::build_create_disk_args(Path::new("disk.qcow2"), "qcow2", 40);
        assert_eq!(
            disk_args,
            vec!["create", "-f", "qcow2", "disk.qcow2", "40G"]
        );
    }

    #[test]
    fn builds_aarch64_gpu_and_usb_input_args() {
        let spec = VmSpec {
            id: "arm-lab".into(),
            name: "ARM Lab".into(),
            architecture: Architecture::Aarch64,
            cpu_cores: 2,
            memory_mib: 2048,
            disk_path: PathBuf::from("data/machines/arm-lab/disk.qcow2"),
            disk_format: DiskFormat::Qcow2,
            disk_size_gib: 20,
            iso_path: None,
            accelerator: AcceleratorKind::Tcg,
            guest_resolution: Resolution::new(1280, 720),
            extra_disks: Vec::new(),
        };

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
        let spec = VmSpec {
            id: "ubuntu-dev".into(),
            name: "Ubuntu Dev".into(),
            architecture: Architecture::X86_64,
            cpu_cores: 2,
            memory_mib: 2048,
            disk_path: PathBuf::from("data/machines/ubuntu-dev/disk.qcow2"),
            disk_format: DiskFormat::Qcow2,
            disk_size_gib: 20,
            iso_path: None,
            accelerator: AcceleratorKind::Tcg,
            guest_resolution: Resolution::new(1280, 720),
            extra_disks: Vec::new(),
        };

        let preview = manager
            .command_preview(None, &spec, AcceleratorKind::Tcg)
            .expect("preview");
        assert!(preview.starts_with("qemu-system-x86_64.exe "));
        assert!(preview.contains("\"Ubuntu Dev\""));
        assert!(preview.contains("-accel tcg"));
    }

    #[test]
    fn builds_qmp_and_extra_disk_arguments() {
        let spec = VmSpec {
            id: "lab-qmp".into(),
            name: "Lab QMP".into(),
            architecture: Architecture::X86_64,
            cpu_cores: 4,
            memory_mib: 4096,
            disk_path: PathBuf::from("data/machines/lab-qmp/disk.qcow2"),
            disk_format: DiskFormat::Qcow2,
            disk_size_gib: 40,
            iso_path: None,
            accelerator: AcceleratorKind::Auto,
            guest_resolution: Resolution::new(1920, 1080),
            extra_disks: vec![rustq_core::ExtraDiskSpec {
                path: PathBuf::from("data/machines/lab-qmp/data-1.qcow2"),
                format: DiskFormat::Qcow2,
                size_gib: 20,
            }],
        };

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
}
