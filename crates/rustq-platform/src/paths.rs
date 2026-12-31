use std::fs;
use std::path::{Path, PathBuf};

use rustq_core::{AppDirectories, CoreError, CoreResult, StorageMode};

/// Marker filename that activates portable mode when placed beside the RustQ executable.
pub const PORTABLE_FLAG_FILE: &str = "portable.flag";

/// Resolves application directories from an executable directory and an optional standard-mode root.
pub fn resolve_directories(
    exe_dir: &Path,
    standard_config_root: Option<PathBuf>,
    standard_data_root: Option<PathBuf>,
) -> CoreResult<AppDirectories> {
    if exe_dir.join(PORTABLE_FLAG_FILE).is_file() {
        let data_dir = exe_dir.join("data");
        return Ok(AppDirectories {
            mode: StorageMode::Portable,
            config_dir: data_dir.clone(),
            machines_dir: data_dir.join("machines"),
            isos_dir: data_dir.join("isos"),
            runtime_dir: data_dir.join("runtime").join("qemu"),
            settings_file: data_dir.join("settings.toml"),
            data_dir,
        });
    }

    let config_root = standard_config_root
        .or_else(dirs::config_dir)
        .unwrap_or_else(|| exe_dir.join("config"));
    let data_root = standard_data_root
        .or_else(dirs::data_local_dir)
        .unwrap_or_else(|| exe_dir.join("data"));

    let config_dir = config_root.join("RustQ");
    let data_dir = data_root.join("RustQ");

    Ok(AppDirectories {
        mode: StorageMode::Standard,
        settings_file: config_dir.join("settings.toml"),
        machines_dir: data_dir.join("machines"),
        isos_dir: data_dir.join("isos"),
        runtime_dir: data_dir.join("runtime").join("qemu"),
        config_dir,
        data_dir,
    })
}

/// Ensures that configuration, machine storage, ISO storage, and runtime directories exist on disk.
pub fn ensure_directories(dirs: &AppDirectories) -> CoreResult<()> {
    for dir in [
        &dirs.config_dir,
        &dirs.data_dir,
        &dirs.machines_dir,
        &dirs.isos_dir,
        &dirs.runtime_dir,
    ] {
        fs::create_dir_all(dir).map_err(|err| {
            CoreError::Platform(format!(
                "failed to create directory '{}': {err}",
                dir.display()
            ))
        })?;
    }
    Ok(())
}

/// Resolves the persistent per-user QEMU runtime directory (e.g. `%LOCALAPPDATA%\RustQ\runtime\qemu`).
pub fn resolve_persistent_runtime_dir(
    exe_dir: &Path,
    standard_data_root: Option<PathBuf>,
) -> PathBuf {
    let data_root = standard_data_root
        .or_else(dirs::data_local_dir)
        .unwrap_or_else(|| exe_dir.join("data"));
    data_root.join("RustQ").join("runtime").join("qemu")
}

/// Resolves the portable QEMU runtime directory next to the RustQ executable.
/// Uses `<exe_dir>/data/runtime/qemu` when `portable.flag` is present, otherwise `<exe_dir>/runtime/qemu`.
pub fn resolve_portable_runtime_dir(exe_dir: &Path) -> PathBuf {
    if exe_dir.join(PORTABLE_FLAG_FILE).is_file() {
        exe_dir.join("data").join("runtime").join("qemu")
    } else {
        exe_dir.join("runtime").join("qemu")
    }
}

/// Resolves the persistent per-user ISO storage directory (e.g. `%LOCALAPPDATA%\RustQ\isos`).
pub fn resolve_persistent_isos_dir(exe_dir: &Path, standard_data_root: Option<PathBuf>) -> PathBuf {
    let data_root = standard_data_root
        .or_else(dirs::data_local_dir)
        .unwrap_or_else(|| exe_dir.join("data"));
    data_root.join("RustQ").join("isos")
}

/// Resolves the portable ISO storage directory next to the RustQ executable.
/// Uses `<exe_dir>/data/isos` when `portable.flag` is present, otherwise `<exe_dir>/isos`.
pub fn resolve_portable_isos_dir(exe_dir: &Path) -> PathBuf {
    if exe_dir.join(PORTABLE_FLAG_FILE).is_file() {
        exe_dir.join("data").join("isos")
    } else {
        exe_dir.join("isos")
    }
}
