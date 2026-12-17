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
    DefaultIsoInspector, DefaultQemuDetector, LocalVmProcessManager, ProcessQemuFactsProber,
    QemuDiskManager,
};
use rustq_runtime::{DefaultRuntimeManager, REMOTE_COMPAT_KB_FILENAME};
use tracing::{info, warn};
use tracing_subscriber::EnvFilter;

fn init_logging() {
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("rustq=info,gpui=warn"));
    let _ = tracing_subscriber::fmt().with_env_filter(filter).try_init();
}

fn load_optional_kb_layer(path: &Path, layer_label: &str) -> Option<KbRegistry> {
    if !path.is_file() {
        return None;
    }
    match std::fs::read_to_string(path) {
        Ok(content) => match KbRegistry::from_toml(&content) {
            Ok(kb) => {
                info!(
                    layer = layer_label,
                    path = %path.display(),
                    rules = kb.rules().len(),
                    "loaded compatibility KB layer"
                );
                Some(kb)
            }
            Err(err) => {
                warn!(
                    layer = layer_label,
                    path = %path.display(),
                    error = %err,
                    "ignoring invalid compatibility KB layer"
                );
                None
            }
        },
        Err(err) => {
            warn!(
                layer = layer_label,
                path = %path.display(),
                error = %err,
                "failed to read compatibility KB layer"
            );
            None
        }
    }
}

fn load_compat_kb(config_dir: &Path) -> KbRegistry {
    let mut layers = vec![KbRegistry::embedded()];

    // Layer 2: Verified remote KB channel (overrides embedded)
    let remote_path = config_dir.join(REMOTE_COMPAT_KB_FILENAME);
    if let Some(remote_kb) = load_optional_kb_layer(&remote_path, "remote") {
        layers.push(remote_kb);
    }

    // Layer 3: Local user overrides (highest priority)
    let local_path = config_dir.join("compat-kb-local.toml");
    if let Some(local_kb) = load_optional_kb_layer(&local_path, "local") {
        layers.push(local_kb);
    }

    KbRegistry::merge_layers(&layers)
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

    let iso_inspector = Arc::new(DefaultIsoInspector::new());

    let compat_services = CompatServices {
        host_facts: platform.clone(),
        qemu_prober,
        iso_inspector,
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
