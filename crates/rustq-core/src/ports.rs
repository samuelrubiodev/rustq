use std::path::PathBuf;
use std::sync::Arc;

use crate::domain::{
    AppDirectories, HostCapabilities, QemuDetectionReport, RuntimeInstallPlan, RuntimeInstallStage,
    VmSpec,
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
}

/// Read-only catalog of configured virtual machines (returns empty list in Phase 1).
pub trait MachineCatalog: Send + Sync {
    fn list_machines(&self) -> CoreResult<Vec<VmSpec>>;
}

/// Empty catalog used in Phase 1 while the VM creation & storage engine is developed in Phase 2.
#[derive(Debug, Default)]
pub struct EmptyMachineCatalog;

impl MachineCatalog for EmptyMachineCatalog {
    fn list_machines(&self) -> CoreResult<Vec<VmSpec>> {
        Ok(Vec::new())
    }
}

/// Dependency container injected from `rustq-desktop` into `rustq-ui`.
#[derive(Clone)]
pub struct AppServices {
    pub platform: Arc<dyn PlatformProvider>,
    pub settings_repo: Arc<dyn SettingsRepository>,
    pub qemu_detector: Arc<dyn QemuDetector>,
    pub runtime_manager: Arc<dyn RuntimeManager>,
    pub machine_catalog: Arc<dyn MachineCatalog>,
}
