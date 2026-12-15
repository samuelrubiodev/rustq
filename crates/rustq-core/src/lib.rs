pub mod domain;
pub mod error;
pub mod ports;
pub mod settings;

pub use domain::{
    AcceleratorKind, AppDirectories, AppLanguage, Architecture, DiskFormat,
    GUEST_RESOLUTION_PRESETS, HostCapabilities, QemuDetectionReport, QemuInstallation, QemuSource,
    Resolution, RuntimeInstallPlan, RuntimeInstallStage, StorageMode, ThemeMode, VmSpec, VmStatus,
    WINDOW_RESOLUTION_PRESETS,
};
pub use error::{CoreError, CoreResult};
pub use ports::{
    AppServices, EmptyMachineCatalog, MachineCatalog, PlatformProvider, QemuDetector,
    RuntimeManager, SettingsRepository,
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
        };
        assert!(spec.validate().is_ok());

        let mut bad = spec.clone();
        bad.name = "   ".into();
        assert!(bad.validate().is_err());
    }
}
