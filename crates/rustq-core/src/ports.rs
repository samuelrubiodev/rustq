use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use crate::domain::{
    AcceleratorKind, AppDirectories, DiskFormat, DiskInfo, DisplayWindowMode, HostCapabilities,
    IsoCatalogEntry, IsoDownloadStage, IsoImageEntry, IsoStorageLocation, QemuDetectionReport,
    QemuInstallation, RuntimeInstallLocation, RuntimeInstallPlan, RuntimeInstallStage,
    VmProcessInfo, VmRunState, VmSnapshot, VmSpec,
};
use crate::error::CoreResult;
use crate::settings::AppSettings;

/// Platform-specific path resolution and capability probing.
pub trait PlatformProvider: Send + Sync {
    fn directories(&self) -> &AppDirectories;
    fn capabilities(&self) -> HostCapabilities;
    fn executable_name(&self, stem: &str) -> String;
    fn well_known_qemu_dirs(&self) -> Vec<PathBuf>;
    fn system_path_dirs(&self) -> Vec<PathBuf>;
    /// Persistent per-user runtime directory (e.g. `%LOCALAPPDATA%\RustQ\runtime\qemu`).
    fn persistent_runtime_dir(&self) -> PathBuf {
        self.directories().runtime_dir.clone()
    }
    /// Portable runtime directory next to the RustQ executable (e.g. `<exe_dir>\runtime\qemu`).
    fn portable_runtime_dir(&self) -> PathBuf {
        self.directories().runtime_dir.clone()
    }
    /// Resolves the managed QEMU runtime directory for the selected install location.
    fn runtime_dir_for(&self, location: RuntimeInstallLocation) -> PathBuf {
        match location {
            RuntimeInstallLocation::Persistent => self.persistent_runtime_dir(),
            RuntimeInstallLocation::Portable => self.portable_runtime_dir(),
        }
    }
    /// Persistent per-user ISO storage directory.
    fn persistent_isos_dir(&self) -> PathBuf {
        self.directories().isos_dir.clone()
    }
    /// Portable ISO storage directory next to the RustQ executable.
    fn portable_isos_dir(&self) -> PathBuf {
        self.directories().isos_dir.clone()
    }
    /// Resolves the effective ISO storage directory for the provided settings.
    fn isos_dir_for(&self, settings: &AppSettings) -> PathBuf {
        match settings.iso_storage_location {
            IsoStorageLocation::Persistent => self.persistent_isos_dir(),
            IsoStorageLocation::Portable => self.portable_isos_dir(),
            IsoStorageLocation::Custom => settings
                .custom_iso_dir
                .as_ref()
                .filter(|p| !p.as_os_str().is_empty())
                .cloned()
                .unwrap_or_else(|| self.persistent_isos_dir()),
        }
    }
    /// Opens the given directory (or the parent directory of a file) in the host OS file manager.
    fn open_in_file_manager(&self, _path: &Path) -> CoreResult<()> {
        Err(crate::CoreError::Platform(
            "opening file manager is not supported on this platform".into(),
        ))
    }
    /// Opens a validated HTTPS URL in the host OS default web browser.
    fn open_external_url(&self, _url: &str) -> CoreResult<()> {
        Err(crate::CoreError::Platform(
            "opening external URLs is not supported on this platform".into(),
        ))
    }
    /// Brings the main native OS window belonging to `pid` to the foreground.
    fn focus_window_by_pid(&self, _pid: u32) -> CoreResult<()> {
        Err(crate::CoreError::Platform(
            "focusing an external window by PID is not supported on this platform".into(),
        ))
    }
}

/// Persistence port for loading and saving application settings.
pub trait SettingsRepository: Send + Sync {
    fn load(&self) -> CoreResult<AppSettings>;
    fn save(&self, settings: &AppSettings) -> CoreResult<()>;
}

/// Engine detection port implemented by `rustq-qemu`.
pub trait QemuDetector: Send + Sync {
    fn detect(&self, settings: &AppSettings) -> QemuDetectionReport;
}

/// Runtime download, verification, and portable installation port implemented by `rustq-runtime`.
pub trait RuntimeManager: Send + Sync {
    fn current_install_plan(&self) -> CoreResult<RuntimeInstallPlan>;
    /// Fetches the latest `runtime-manifest.toml` from the official release channel,
    /// caches it locally, and returns the updated install plan for the current platform.
    fn refresh_remote_manifest(&self) -> CoreResult<RuntimeInstallPlan>;
    fn install_runtime(
        &self,
        on_progress: &(dyn Fn(RuntimeInstallStage) + Send + Sync),
    ) -> CoreResult<PathBuf>;
    fn install_from_local_archive(
        &self,
        archive_path: &Path,
        expected_sha256: Option<&str>,
        on_progress: &(dyn Fn(RuntimeInstallStage) + Send + Sync),
    ) -> CoreResult<PathBuf>;
    /// Installs the published portable runtime into an explicit target directory.
    fn install_runtime_to(
        &self,
        _destination_dir: &Path,
        on_progress: &(dyn Fn(RuntimeInstallStage) + Send + Sync),
    ) -> CoreResult<PathBuf> {
        self.install_runtime(on_progress)
    }
    /// Extracts and verifies a local portable QEMU archive into an explicit target directory.
    fn install_from_local_archive_to(
        &self,
        archive_path: &Path,
        _destination_dir: &Path,
        expected_sha256: Option<&str>,
        on_progress: &(dyn Fn(RuntimeInstallStage) + Send + Sync),
    ) -> CoreResult<PathBuf> {
        self.install_from_local_archive(archive_path, expected_sha256, on_progress)
    }
}

/// Persistent catalog of configured virtual machines stored under the active machines directory.
pub trait MachineCatalog: Send + Sync {
    fn list_machines(&self, storage_dir: &Path) -> CoreResult<Vec<VmSpec>>;
    fn save_machine(&self, storage_dir: &Path, spec: &VmSpec) -> CoreResult<()>;
    fn delete_machine(&self, storage_dir: &Path, vm_id: &str) -> CoreResult<()>;
}

/// Virtual disk and snapshot management port implemented by `rustq-qemu` using `qemu-img`.
pub trait DiskManager: Send + Sync {
    fn create_disk(
        &self,
        qemu_img: &Path,
        disk_path: &Path,
        format: DiskFormat,
        size_gib: u32,
    ) -> CoreResult<()>;
    fn inspect_disk(&self, qemu_img: &Path, disk_path: &Path) -> CoreResult<DiskInfo>;
    fn resize_disk(&self, qemu_img: &Path, disk_path: &Path, new_size_gib: u32) -> CoreResult<()>;
    fn list_snapshots(&self, qemu_img: &Path, disk_path: &Path) -> CoreResult<Vec<VmSnapshot>>;
    fn create_snapshot(&self, qemu_img: &Path, disk_path: &Path, name: &str) -> CoreResult<()>;
    fn restore_snapshot(&self, qemu_img: &Path, disk_path: &Path, name: &str) -> CoreResult<()>;
    fn delete_snapshot(&self, qemu_img: &Path, disk_path: &Path, name: &str) -> CoreResult<()>;
}

/// QEMU VM process lifecycle, QMP control, and live log capture port implemented by `rustq-qemu`.
pub trait VmProcessManager: Send + Sync {
    fn start_vm(
        &self,
        installation: &QemuInstallation,
        spec: &VmSpec,
        resolved_accelerator: AcceleratorKind,
    ) -> CoreResult<VmProcessInfo>;
    /// Force-terminates the QEMU process immediately.
    fn stop_vm(&self, vm_id: &str) -> CoreResult<()>;
    /// Requests a graceful ACPI shutdown via QMP (`system_powerdown`).
    fn shutdown_vm_acpi(&self, vm_id: &str) -> CoreResult<()>;
    /// Requests a guest reset via QMP (`system_reset`).
    fn reset_vm(&self, vm_id: &str) -> CoreResult<()>;
    /// Pauses VM execution via QMP (`stop`).
    fn pause_vm(&self, vm_id: &str) -> CoreResult<()>;
    /// Resumes a paused VM via QMP (`cont`).
    fn resume_vm(&self, vm_id: &str) -> CoreResult<()>;
    /// Returns the live state (`Stopped`, `Running`, or `Paused`) for a VM.
    fn vm_run_state(&self, vm_id: &str) -> VmRunState;
    fn running_vm_ids(&self) -> Vec<String>;
    /// Returns captured QEMU stdout/stderr diagnostic lines for a VM.
    fn vm_logs(&self, vm_id: &str) -> Vec<String>;
    /// Clears the captured diagnostic log buffer for a VM.
    fn clear_vm_logs(&self, vm_id: &str);
    /// Returns the last observed process exit code for a VM, if available.
    fn last_exit_code(&self, _vm_id: &str) -> Option<i32> {
        None
    }
    /// Returns the local loopback VNC TCP port (`>= 5900`) for a running VM, if enabled.
    fn vnc_port(&self, _vm_id: &str) -> Option<u16> {
        None
    }
    /// Returns the live OS process ID for a running VM, if running.
    fn pid(&self, _vm_id: &str) -> Option<u32> {
        None
    }
    /// Returns the effective display presentation mode a running VM was launched with.
    fn display_mode(&self, _vm_id: &str) -> DisplayWindowMode {
        DisplayWindowMode::Embedded
    }
    fn command_preview(
        &self,
        installation: Option<&QemuInstallation>,
        spec: &VmSpec,
        resolved_accelerator: AcceleratorKind,
    ) -> CoreResult<String>;
}

/// ISO image storage, local reference index, and official catalog download port.
pub trait IsoImageManager: Send + Sync {
    fn list_images(&self, settings: &AppSettings) -> CoreResult<Vec<IsoImageEntry>>;
    fn register_local_image(&self, path: &Path) -> CoreResult<IsoImageEntry>;
    fn remove_image(&self, settings: &AppSettings, id: &str, delete_file: bool) -> CoreResult<()>;
    /// Returns cached resolved catalog entries if available, or seed definitions without network I/O.
    fn catalog_entries(&self) -> CoreResult<Vec<IsoCatalogEntry>>;
    /// Syncs remote catalog metadata if available, resolves latest official stable releases and
    /// SHA-256 digests, and persists the result in the local catalog cache.
    fn refresh_catalog(&self) -> CoreResult<Vec<IsoCatalogEntry>>;
    fn download_catalog_image(
        &self,
        settings: &AppSettings,
        catalog_id: &str,
        cancel: Arc<AtomicBool>,
        on_progress: &(dyn Fn(IsoDownloadStage) + Send + Sync),
    ) -> CoreResult<IsoImageEntry>;
}

/// Dependency container injected from `rustq-desktop` into `rustq-ui`.
#[derive(Clone)]
pub struct AppServices {
    pub platform: Arc<dyn PlatformProvider>,
    pub settings_repo: Arc<dyn SettingsRepository>,
    pub qemu_detector: Arc<dyn QemuDetector>,
    pub runtime_manager: Arc<dyn RuntimeManager>,
    pub iso_manager: Arc<dyn IsoImageManager>,
    pub machine_catalog: Arc<dyn MachineCatalog>,
    pub disk_manager: Arc<dyn DiskManager>,
    pub vm_runner: Arc<dyn VmProcessManager>,
}
