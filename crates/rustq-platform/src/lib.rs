pub mod catalog;
pub mod facts;
pub mod linux_desktop;
pub mod linux_xkb;
pub mod os;
pub mod paths;
pub mod raw_keyboard;
pub mod storage;

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use rustq_compat::{HostFacts, HostFactsProvider};
use rustq_core::{AppDirectories, CoreError, CoreResult, HostCapabilities, PlatformProvider};

pub use catalog::TomlMachineCatalog;
pub use linux_desktop::ensure_linux_desktop_integration;
pub use os::focus_window_by_pid;
pub use paths::{
    PORTABLE_FLAG_FILE, ensure_directories, resolve_directories, resolve_persistent_isos_dir,
    resolve_persistent_runtime_dir, resolve_portable_isos_dir, resolve_portable_runtime_dir,
};
pub use storage::TomlSettingsRepository;

/// Host OS implementation of [`PlatformProvider`].
#[derive(Debug, Clone)]
pub struct HostPlatform {
    directories: AppDirectories,
    persistent_runtime_dir: PathBuf,
    portable_runtime_dir: PathBuf,
    persistent_isos_dir: PathBuf,
    portable_isos_dir: PathBuf,
    cached_capabilities: OnceLock<HostCapabilities>,
    cached_host_facts: OnceLock<HostFacts>,
}

impl HostPlatform {
    /// Initializes the host platform layer, automatically detecting portable mode via `portable.flag`.
    pub fn initialize() -> CoreResult<Self> {
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(PathBuf::from))
            .or_else(|| std::env::current_dir().ok())
            .ok_or_else(|| {
                CoreError::Platform("unable to determine executable directory".into())
            })?;

        let directories = resolve_directories(&exe_dir, None, None)?;
        let persistent_runtime_dir = resolve_persistent_runtime_dir(&exe_dir, None);
        let portable_runtime_dir = resolve_portable_runtime_dir(&exe_dir);
        let persistent_isos_dir = resolve_persistent_isos_dir(&exe_dir, None);
        let portable_isos_dir = resolve_portable_isos_dir(&exe_dir);
        ensure_directories(&directories)?;

        Ok(Self {
            directories,
            persistent_runtime_dir,
            portable_runtime_dir,
            persistent_isos_dir,
            portable_isos_dir,
            cached_capabilities: OnceLock::new(),
            cached_host_facts: OnceLock::new(),
        })
    }

    /// Creates a `HostPlatform` rooted at an explicit directory (useful for tests).
    pub fn with_directories(directories: AppDirectories) -> Self {
        let persistent_runtime_dir = directories.runtime_dir.clone();
        let portable_runtime_dir = directories.runtime_dir.clone();
        let persistent_isos_dir = directories.isos_dir.clone();
        let portable_isos_dir = directories.isos_dir.clone();
        Self {
            directories,
            persistent_runtime_dir,
            portable_runtime_dir,
            persistent_isos_dir,
            portable_isos_dir,
            cached_capabilities: OnceLock::new(),
            cached_host_facts: OnceLock::new(),
        }
    }

    /// Creates a `HostPlatform` with explicit persistent and portable runtime paths (useful for tests).
    pub fn with_runtime_dirs(
        directories: AppDirectories,
        persistent_runtime_dir: PathBuf,
        portable_runtime_dir: PathBuf,
    ) -> Self {
        let persistent_isos_dir = directories.isos_dir.clone();
        let portable_isos_dir = directories.isos_dir.clone();
        Self {
            directories,
            persistent_runtime_dir,
            portable_runtime_dir,
            persistent_isos_dir,
            portable_isos_dir,
            cached_capabilities: OnceLock::new(),
            cached_host_facts: OnceLock::new(),
        }
    }

    /// Creates a `HostPlatform` with explicit persistent and portable ISO storage paths (useful for tests).
    pub fn with_isos_dirs(
        directories: AppDirectories,
        persistent_isos_dir: PathBuf,
        portable_isos_dir: PathBuf,
    ) -> Self {
        let persistent_runtime_dir = directories.runtime_dir.clone();
        let portable_runtime_dir = directories.runtime_dir.clone();
        Self {
            directories,
            persistent_runtime_dir,
            portable_runtime_dir,
            persistent_isos_dir,
            portable_isos_dir,
            cached_capabilities: OnceLock::new(),
            cached_host_facts: OnceLock::new(),
        }
    }
}

impl PlatformProvider for HostPlatform {
    fn directories(&self) -> &AppDirectories {
        &self.directories
    }

    fn persistent_runtime_dir(&self) -> PathBuf {
        self.persistent_runtime_dir.clone()
    }

    fn portable_runtime_dir(&self) -> PathBuf {
        self.portable_runtime_dir.clone()
    }

    fn persistent_isos_dir(&self) -> PathBuf {
        self.persistent_isos_dir.clone()
    }

    fn portable_isos_dir(&self) -> PathBuf {
        self.portable_isos_dir.clone()
    }

    fn capabilities(&self) -> HostCapabilities {
        self.cached_capabilities
            .get_or_init(|| {
                let logical_cpus = std::thread::available_parallelism()
                    .map(|n| n.get().min(u16::MAX as usize) as u16)
                    .unwrap_or(4);

                let cpu_model = os::host_cpu_model();
                HostCapabilities {
                    os_name: os::os_display_name(),
                    arch: std::env::consts::ARCH.to_string(),
                    logical_cpus,
                    total_memory_mib: os::total_memory_mib(),
                    available_accelerators: os::available_accelerators(),
                    cpu_model,
                    hypervisor_note: os::hypervisor_note(),
                }
            })
            .clone()
    }

    fn executable_name(&self, stem: &str) -> String {
        os::executable_name(stem)
    }

    fn well_known_qemu_dirs(&self) -> Vec<PathBuf> {
        os::well_known_qemu_dirs()
    }

    fn system_path_dirs(&self) -> Vec<PathBuf> {
        std::env::var_os("PATH")
            .map(|val| std::env::split_paths(&val).collect())
            .unwrap_or_default()
    }

    fn open_in_file_manager(&self, path: &Path) -> CoreResult<()> {
        os::open_in_file_manager(path)
    }

    fn open_external_url(&self, url: &str) -> CoreResult<()> {
        os::open_external_url(url)
    }

    fn focus_window_by_pid(&self, pid: u32) -> CoreResult<()> {
        os::focus_window_by_pid(pid)
    }
}

impl HostFactsProvider for HostPlatform {
    fn host_facts(&self) -> HostFacts {
        self.cached_host_facts
            .get_or_init(facts::probe_host_facts)
            .clone()
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use rustq_core::{
        AcceleratorKind, AppLanguage, Architecture, BootOrder, DiskFormat, FirmwareMode,
        MachineCatalog, NetworkConfig, QemuTuningConfig, Resolution, SecurityConfig,
        SettingsRepository, StorageMode, ThemeMode, VmSpec,
    };
    use tempfile::tempdir;

    use super::*;

    #[test]
    fn detects_portable_mode_when_flag_is_present() {
        let temp = tempdir().expect("tempdir");
        fs::write(temp.path().join(PORTABLE_FLAG_FILE), "").expect("create portable.flag");

        let dirs = resolve_directories(temp.path(), None, None).expect("resolve");
        assert_eq!(dirs.mode, StorageMode::Portable);
        assert_eq!(dirs.settings_file, temp.path().join("data/settings.toml"));
        assert_eq!(dirs.machines_dir, temp.path().join("data/machines"));
        assert_eq!(dirs.isos_dir, temp.path().join("data/isos"));
        assert_eq!(dirs.runtime_dir, temp.path().join("data/runtime/qemu"));
    }

    #[test]
    fn uses_standard_directories_when_flag_is_absent() {
        let temp = tempdir().expect("tempdir");
        let cfg = temp.path().join("cfg");
        let dat = temp.path().join("dat");

        let dirs = resolve_directories(temp.path(), Some(cfg.clone()), Some(dat.clone()))
            .expect("resolve");
        assert_eq!(dirs.mode, StorageMode::Standard);
        assert_eq!(dirs.settings_file, cfg.join("RustQ/settings.toml"));
        assert_eq!(dirs.machines_dir, dat.join("RustQ/machines"));
        assert_eq!(dirs.isos_dir, dat.join("RustQ/isos"));
    }

    #[test]
    fn settings_toml_roundtrip_persists_all_fields() {
        let temp = tempdir().expect("tempdir");
        let settings_path = temp.path().join("data/settings.toml");
        let repo = TomlSettingsRepository::new(settings_path, temp.path().join("data/machines"));

        let mut settings = repo.load().expect("default load");
        settings.language = AppLanguage::En;
        settings.theme = ThemeMode::Dark;
        settings.default_cpu_cores = 6;
        settings.default_memory_mib = 8192;
        settings.auto_detect_qemu = false;

        repo.save(&settings).expect("save");
        let reloaded = repo.load().expect("reload");
        assert_eq!(reloaded, settings);
    }

    #[test]
    fn machine_catalog_saves_lists_and_deletes_machines() {
        let temp = tempdir().expect("tempdir");
        let machines_dir = temp.path().join("machines");
        let catalog = TomlMachineCatalog::new();

        assert!(
            catalog
                .list_machines(&machines_dir)
                .expect("empty list")
                .is_empty()
        );

        let spec = VmSpec {
            id: "debian-12".into(),
            name: "Debian 12".into(),
            architecture: Architecture::X86_64,
            cpu_cores: 4,
            memory_mib: 4096,
            disk_path: machines_dir.join("debian-12/disk.qcow2"),
            disk_format: DiskFormat::Qcow2,
            disk_size_gib: 40,
            iso_path: None,
            accelerator: AcceleratorKind::Auto,
            guest_resolution: Resolution::new(1920, 1080),
            auto_guest_resolution: true,
            clipboard_sharing: true,
            extra_disks: Vec::new(),
            firmware: FirmwareMode::Uefi,
            boot_order: BootOrder::DiskThenIso,
            network: NetworkConfig::default(),
            qemu_tuning: QemuTuningConfig::default(),
            security: SecurityConfig::default(),
            guest_os: rustq_core::GuestOsProfile::default(),
        };

        catalog
            .save_machine(&machines_dir, &spec)
            .expect("save machine");

        let listed = catalog.list_machines(&machines_dir).expect("list");
        assert_eq!(listed, vec![spec]);

        assert!(catalog.delete_machine(&machines_dir, "../escape").is_err());

        catalog
            .delete_machine(&machines_dir, "debian-12")
            .expect("delete");
        assert!(
            catalog
                .list_machines(&machines_dir)
                .expect("empty after delete")
                .is_empty()
        );
    }

    #[test]
    fn capabilities_are_cached_across_repeated_calls() {
        let temp = tempdir().expect("tempdir");
        let dirs = resolve_directories(temp.path(), None, None).expect("resolve");
        let platform = HostPlatform::with_directories(dirs);

        let first = platform.capabilities();
        let second = platform.capabilities();
        assert_eq!(first, second);
    }

    #[test]
    fn resolves_distinct_persistent_and_portable_runtime_dirs() {
        let temp = tempdir().expect("tempdir");
        let dat = temp.path().join("local_appdata");

        let persistent = resolve_persistent_runtime_dir(temp.path(), Some(dat.clone()));
        let portable_without_flag = resolve_portable_runtime_dir(temp.path());
        assert_eq!(persistent, dat.join("RustQ/runtime/qemu"));
        assert_eq!(portable_without_flag, temp.path().join("runtime/qemu"));

        fs::write(temp.path().join(PORTABLE_FLAG_FILE), "").expect("create portable.flag");
        let portable_with_flag = resolve_portable_runtime_dir(temp.path());
        assert_eq!(portable_with_flag, temp.path().join("data/runtime/qemu"));
    }

    #[test]
    fn resolves_iso_storage_dirs_for_all_modes() {
        use rustq_core::{AppSettings, IsoStorageLocation};

        let temp = tempdir().expect("tempdir");
        let dat = temp.path().join("local_appdata");

        let persistent = resolve_persistent_isos_dir(temp.path(), Some(dat.clone()));
        let portable_without_flag = resolve_portable_isos_dir(temp.path());
        assert_eq!(persistent, dat.join("RustQ/isos"));
        assert_eq!(portable_without_flag, temp.path().join("isos"));

        fs::write(temp.path().join(PORTABLE_FLAG_FILE), "").expect("create portable.flag");
        let portable_with_flag = resolve_portable_isos_dir(temp.path());
        assert_eq!(portable_with_flag, temp.path().join("data/isos"));

        let dirs = resolve_directories(temp.path(), None, Some(dat)).expect("resolve");
        let platform =
            HostPlatform::with_isos_dirs(dirs, persistent.clone(), portable_with_flag.clone());

        let mut settings = AppSettings {
            iso_storage_location: IsoStorageLocation::Persistent,
            ..AppSettings::default()
        };
        assert_eq!(platform.isos_dir_for(&settings), persistent);

        settings.iso_storage_location = IsoStorageLocation::Portable;
        assert_eq!(platform.isos_dir_for(&settings), portable_with_flag);

        let custom = temp.path().join("my-isos");
        settings.iso_storage_location = IsoStorageLocation::Custom;
        settings.custom_iso_dir = Some(custom.clone());
        assert_eq!(platform.isos_dir_for(&settings), custom);

        settings.custom_iso_dir = None;
        assert_eq!(platform.isos_dir_for(&settings), persistent);
    }
}
