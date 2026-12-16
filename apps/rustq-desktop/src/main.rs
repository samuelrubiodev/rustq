#![cfg_attr(
    all(target_os = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]

use std::sync::Arc;

use anyhow::Result;
use rustq_core::{AppServices, PlatformProvider};
use rustq_platform::{HostPlatform, TomlMachineCatalog, TomlSettingsRepository};
use rustq_qemu::{DefaultQemuDetector, LocalVmProcessManager, QemuDiskManager};
use rustq_runtime::DefaultRuntimeManager;
use tracing::info;
use tracing_subscriber::EnvFilter;

fn init_logging() {
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("rustq=info,gpui=warn"));
    let _ = tracing_subscriber::fmt().with_env_filter(filter).try_init();
}

fn compose_services() -> Result<AppServices> {
    let platform = Arc::new(HostPlatform::initialize()?);
    let dirs = platform.directories().clone();

    info!(
        mode = ?dirs.mode,
        settings = %dirs.settings_file.display(),
        machines = %dirs.machines_dir.display(),
        runtime = %dirs.runtime_dir.display(),
        "initialized RustQ platform directories"
    );

    let settings_repo = Arc::new(TomlSettingsRepository::new(
        dirs.settings_file,
        dirs.machines_dir,
    ));
    let qemu_detector = Arc::new(DefaultQemuDetector::new(platform.clone()));
    let runtime_manager = Arc::new(DefaultRuntimeManager::new(platform.clone())?);
    let machine_catalog = Arc::new(TomlMachineCatalog::new());
    let disk_manager = Arc::new(QemuDiskManager::new());
    let vm_runner = Arc::new(LocalVmProcessManager::new(platform.clone()));

    Ok(AppServices {
        platform,
        settings_repo,
        qemu_detector,
        runtime_manager,
        machine_catalog,
        disk_manager,
        vm_runner,
    })
}

fn main() -> Result<()> {
    init_logging();
    let services = compose_services()?;
    rustq_ui::run_app(services);
    Ok(())
}
