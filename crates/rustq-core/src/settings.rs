use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::domain::{
    AcceleratorKind, AppLanguage, DiskFormat, DisplayWindowMode, IsoStorageLocation, Resolution,
    RuntimeInstallLocation, ThemeMode,
};
use crate::error::{CoreError, CoreResult};

fn default_true() -> bool {
    true
}

/// Persistent user preferences stored in `settings.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    /// Interface language (`es` or `en`).
    pub language: AppLanguage,
    /// Visual theme (`light`, `dark`, or `auto`).
    pub theme: ThemeMode,
    /// Preferred startup size of the RustQ desktop window.
    pub window_resolution: Resolution,
    /// Preferred default display resolution for newly created guest VMs.
    pub guest_resolution: Resolution,
    /// When enabled, dynamically fits the guest resolution to the console viewport via RFB resize.
    #[serde(default = "default_true")]
    pub auto_guest_resolution: bool,
    /// Root directory where virtual machine configurations and disks are stored.
    pub vm_storage_dir: PathBuf,
    /// Optional manually configured directory containing QEMU binaries.
    pub manual_qemu_path: Option<PathBuf>,
    /// Whether RustQ should automatically scan for QEMU installations.
    pub auto_detect_qemu: bool,
    /// Default vCPU count for new virtual machines.
    pub default_cpu_cores: u16,
    /// Default memory allocation in MiB for new virtual machines.
    pub default_memory_mib: u32,
    /// Default virtual disk size in GiB.
    pub default_disk_size_gib: u32,
    /// Default virtual disk image format.
    pub default_disk_format: DiskFormat,
    /// Preferred virtualization acceleration backend.
    pub preferred_accelerator: AcceleratorKind,
    /// When enabled, exposes advanced QEMU/compatibility controls and decision traces.
    #[serde(default)]
    pub advanced_mode: bool,
    /// When enabled alongside `advanced_mode`, runs `rustq-compat` in `PolicyMode::Strict`.
    #[serde(default)]
    pub strict_compat_policy: bool,
    /// Where RustQ downloads and stores the managed portable QEMU runtime.
    #[serde(default)]
    pub runtime_install_location: RuntimeInstallLocation,
    /// Where RustQ stores and auto-scans managed ISO images.
    #[serde(default)]
    pub iso_storage_location: IsoStorageLocation,
    /// Optional custom directory used when `iso_storage_location` is `Custom`.
    #[serde(default)]
    pub custom_iso_dir: Option<PathBuf>,
    /// Where running VM consoles are presented (`embedded` inside RustQ or `external_qemu`).
    #[serde(default)]
    pub display_window_mode: DisplayWindowMode,
    /// Identifier of the last selected virtual machine in the dashboard.
    #[serde(default)]
    pub last_selected_vm_id: Option<String>,
    /// Last active detail tab in the dashboard.
    #[serde(default)]
    pub last_vm_tab: Option<String>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            language: AppLanguage::Es,
            theme: ThemeMode::Auto,
            window_resolution: Resolution::new(1280, 800),
            guest_resolution: Resolution::new(1920, 1080),
            auto_guest_resolution: true,
            vm_storage_dir: PathBuf::from("data/machines"),
            manual_qemu_path: None,
            auto_detect_qemu: true,
            default_cpu_cores: 4,
            default_memory_mib: 4096,
            default_disk_size_gib: 40,
            default_disk_format: DiskFormat::Qcow2,
            preferred_accelerator: AcceleratorKind::Auto,
            advanced_mode: false,
            strict_compat_policy: false,
            runtime_install_location: RuntimeInstallLocation::Persistent,
            iso_storage_location: IsoStorageLocation::Persistent,
            custom_iso_dir: None,
            display_window_mode: DisplayWindowMode::Embedded,
            last_selected_vm_id: None,
            last_vm_tab: None,
        }
    }
}

impl AppSettings {
    /// Creates default settings anchored to the resolved platform machines directory.
    pub fn with_default_machines_dir(machines_dir: PathBuf) -> Self {
        Self {
            vm_storage_dir: machines_dir,
            ..Self::default()
        }
    }

    /// Validates all preference values before persisting or applying them.
    pub fn validate(&self) -> CoreResult<()> {
        self.window_resolution
            .validate("window resolution", 900, 600)?;
        self.guest_resolution
            .validate("guest resolution", 640, 480)?;

        if self.vm_storage_dir.as_os_str().is_empty() {
            return Err(CoreError::Validation(
                "VM storage directory cannot be empty".into(),
            ));
        }

        if let Some(ref custom_iso_dir) = self.custom_iso_dir
            && (custom_iso_dir.as_os_str().is_empty()
                || custom_iso_dir.to_string_lossy().trim().is_empty())
        {
            return Err(CoreError::Validation(
                "Custom ISO directory must be omitted or non-empty".into(),
            ));
        }

        if self.iso_storage_location == IsoStorageLocation::Custom && self.custom_iso_dir.is_none()
        {
            return Err(CoreError::Validation(
                "Custom ISO directory is required when ISO storage location is custom".into(),
            ));
        }

        if let Some(ref manual_path) = self.manual_qemu_path
            && manual_path.as_os_str().is_empty()
        {
            return Err(CoreError::Validation(
                "Manual QEMU path must be omitted or non-empty".into(),
            ));
        }

        if self.default_cpu_cores == 0 || self.default_cpu_cores > 128 {
            return Err(CoreError::Validation(format!(
                "Default CPU cores must be between 1 and 128, got {}",
                self.default_cpu_cores
            )));
        }

        if self.default_memory_mib < 512 || self.default_memory_mib > 262_144 {
            return Err(CoreError::Validation(format!(
                "Default RAM must be between 512 MiB and 262144 MiB, got {}",
                self.default_memory_mib
            )));
        }

        if self.default_disk_size_gib < 4 || self.default_disk_size_gib > 16_384 {
            return Err(CoreError::Validation(format!(
                "Default disk size must be between 4 GiB and 16384 GiB, got {}",
                self.default_disk_size_gib
            )));
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::AppSettings;

    #[test]
    fn default_settings_start_in_simple_automatic_mode() {
        let settings = AppSettings::default();
        assert!(!settings.advanced_mode);
        assert!(!settings.strict_compat_policy);
        assert_eq!(settings.last_selected_vm_id, None);
        assert_eq!(settings.last_vm_tab, None);
    }

    #[test]
    fn legacy_settings_toml_defaults_session_restore_fields() {
        let legacy = r#"
language = "es"
theme = "dark"
default_cpu_cores = 4
default_memory_mib = 4096
default_disk_size_gib = 40
"#;
        let parsed: AppSettings = toml::from_str(legacy).expect("legacy settings should parse");
        assert_eq!(parsed.last_selected_vm_id, None);
        assert_eq!(parsed.last_vm_tab, None);
    }

    #[test]
    fn session_restore_fields_round_trip() {
        let settings = AppSettings {
            last_selected_vm_id: Some("ubuntu-dev".into()),
            last_vm_tab: Some("snapshots".into()),
            ..AppSettings::default()
        };
        let encoded = toml::to_string(&settings).expect("serialize settings");
        let decoded: AppSettings = toml::from_str(&encoded).expect("deserialize settings");
        assert_eq!(decoded.last_selected_vm_id.as_deref(), Some("ubuntu-dev"));
        assert_eq!(decoded.last_vm_tab.as_deref(), Some("snapshots"));
    }

    #[test]
    fn legacy_settings_toml_defaults_iso_storage_fields() {
        let legacy = r#"
language = "en"
theme = "light"
default_cpu_cores = 2
default_memory_mib = 2048
default_disk_size_gib = 20
"#;
        let parsed: AppSettings = toml::from_str(legacy).expect("legacy settings should parse");
        assert_eq!(
            parsed.iso_storage_location,
            super::IsoStorageLocation::Persistent
        );
        assert_eq!(parsed.custom_iso_dir, None);
        assert!(parsed.validate().is_ok());
    }

    #[test]
    fn custom_iso_storage_validation_requires_non_empty_directory() {
        let missing = AppSettings {
            iso_storage_location: super::IsoStorageLocation::Custom,
            custom_iso_dir: None,
            ..AppSettings::default()
        };
        assert!(missing.validate().is_err());

        let empty = AppSettings {
            iso_storage_location: super::IsoStorageLocation::Custom,
            custom_iso_dir: Some(std::path::PathBuf::new()),
            ..AppSettings::default()
        };
        assert!(empty.validate().is_err());

        let whitespace = AppSettings {
            iso_storage_location: super::IsoStorageLocation::Persistent,
            custom_iso_dir: Some(std::path::PathBuf::from("   ")),
            ..AppSettings::default()
        };
        assert!(whitespace.validate().is_err());

        let valid = AppSettings {
            iso_storage_location: super::IsoStorageLocation::Custom,
            custom_iso_dir: Some(std::path::PathBuf::from("/mnt/isos")),
            ..AppSettings::default()
        };
        assert!(valid.validate().is_ok());
    }
}
