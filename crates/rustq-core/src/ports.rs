use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::domain::{
    AcceleratorKind, AppDirectories, DiskFormat, HostCapabilities, QemuDetectionReport,
    QemuInstallation, RuntimeInstallPlan, RuntimeInstallStage, VmProcessInfo, VmSpec,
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
}

/// Persistent catalog of configured virtual machines stored under the active machines directory.
pub trait MachineCatalog: Send + Sync {
    fn list_machines(&self, storage_dir: &Path) -> CoreResult<Vec<VmSpec>>;
    fn save_machine(&self, storage_dir: &Path, spec: &VmSpec) -> CoreResult<()>;
    fn delete_machine(&self, storage_dir: &Path, vm_id: &str) -> CoreResult<()>;
}

/// Virtual disk creation port implemented by `rustq-qemu` using `qemu-img`.
pub trait DiskManager: Send + Sync {
    fn create_disk(
        &self,
        qemu_img: &Path,
        disk_path: &Path,
        format: DiskFormat,
        size_gib: u32,
    ) -> CoreResult<()>;
}

/// QEMU VM process lifecycle port implemented by `rustq-qemu`.
pub trait VmProcessManager: Send + Sync {
    fn start_vm(
        &self,
        installation: &QemuInstallation,
        spec: &VmSpec,
        resolved_accelerator: AcceleratorKind,
    ) -> CoreResult<VmProcessInfo>;
    fn stop_vm(&self, vm_id: &str) -> CoreResult<()>;
    fn running_vm_ids(&self) -> Vec<String>;
    fn command_preview(
        &self,
        installation: Option<&QemuInstallation>,
        spec: &VmSpec,
        resolved_accelerator: AcceleratorKind,
    ) -> CoreResult<String>;
}

/// Dependency container injected from `rustq-desktop` into `rustq-ui`.
#[derive(Clone)]
pub struct AppServices {
    pub platform: Arc<dyn PlatformProvider>,
    pub settings_repo: Arc<dyn SettingsRepository>,
    pub qemu_detector: Arc<dyn QemuDetector>,
    pub runtime_manager: Arc<dyn RuntimeManager>,
    pub machine_catalog: Arc<dyn MachineCatalog>,
    pub disk_manager: Arc<dyn DiskManager>,
    pub vm_runner: Arc<dyn VmProcessManager>,
}
