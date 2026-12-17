#![cfg_attr(
    all(target_os = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]

use std::path::Path;
use std::sync::Arc;

use anyhow::Result;
use rustq_compat::{CompatServices, DefaultCompatEngine, KbRegistry};
use rustq_core::{AppServices, PlatformProvider};
use rustq_platform::{HostPlatform, TomlMachineCatalog, TomlSettingsRepository};
use rustq_qemu::{
    DefaultQemuDetector, LocalVmProcessManager, ProcessQemuFactsProber, QemuDiskManager,
};
use rustq_runtime::DefaultRuntimeManager;
use tracing::{info, warn};
use tracing_subscriber::EnvFilter;

fn init_logging() {
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("rustq=info,gpui=warn"));
    let _ = tracing_subscriber::fmt().with_env_filter(filter).try_init();
}

fn load_compat_kb(config_dir: &Path) -> KbRegistry {
    let embedded = KbRegistry::embedded();
    let local_override = config_dir.join("compat-kb-local.toml");
    if !local_override.is_file() {
        return embedded;
    }

    match std::fs::read_to_string(&local_override) {
        Ok(content) => match KbRegistry::from_toml(&content) {
            Ok(local_kb) => {
                info!(
                    path = %local_override.display(),
                    rules = local_kb.rules().len(),
                    "loaded local compatibility KB overrides"
                );
                KbRegistry::merge_layers(&[embedded, local_kb])
            }
            Err(err) => {
                warn!(
                    path = %local_override.display(),
                    error = %err,
                    "ignoring invalid local compatibility KB override; falling back to embedded KB"
                );
                embedded
            }
        },
        Err(err) => {
            warn!(
                path = %local_override.display(),
                error = %err,
                "failed to read local compatibility KB override; falling back to embedded KB"
            );
            embedded
        }
    }
}

fn compose_services() -> Result<(AppServices, CompatServices)> {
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
        dirs.settings_file.clone(),
        dirs.machines_dir.clone(),
    ));
    let qemu_detector = Arc::new(DefaultQemuDetector::new(platform.clone()));
    let runtime_manager = Arc::new(DefaultRuntimeManager::new(platform.clone())?);
    let machine_catalog = Arc::new(TomlMachineCatalog::new());
    let disk_manager = Arc::new(QemuDiskManager::new());
    let vm_runner = Arc::new(LocalVmProcessManager::new(platform.clone()));

    let kb = load_compat_kb(&dirs.config_dir);
    let qemu_prober = Arc::new(ProcessQemuFactsProber::new(
        Some(dirs.data_dir.join("cache")),
        platform.well_known_qemu_dirs(),
        platform.system_path_dirs(),
        platform.executable_name("swtpm"),
    ));
    let compat_engine = Arc::new(DefaultCompatEngine::with_kb(kb));

    let compat_services = CompatServices {
        host_facts: platform.clone(),
        qemu_prober,
        engine: compat_engine,
        planned_launcher: vm_runner.clone(),
    };

    let app_services = AppServices {
        platform,
        settings_repo,
        qemu_detector,
        runtime_manager,
        machine_catalog,
        disk_manager,
        vm_runner,
    };

    Ok((app_services, compat_services))
}

fn main() -> Result<()> {
    init_logging();
    let (services, compat_services) = compose_services()?;
    rustq_ui::run_app(services, compat_services);
    Ok(())
}
