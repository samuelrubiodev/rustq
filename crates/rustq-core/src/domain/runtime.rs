use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// Where a QEMU installation was discovered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QemuSource {
    Manual,
    Portable,
    WellKnownLocation,
    SystemPath,
}

/// Verified QEMU installation metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QemuInstallation {
    pub source: QemuSource,
    pub root_dir: PathBuf,
    pub system_x86_64: PathBuf,
    pub qemu_img: PathBuf,
    pub version: String,
}

/// Result of scanning all candidate locations for QEMU.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QemuDetectionReport {
    Found(QemuInstallation),
    Missing { searched_locations: Vec<PathBuf> },
}

/// Target location where RustQ downloads and stores the managed portable QEMU runtime.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum RuntimeInstallLocation {
    /// Persistent per-user OS data directory (e.g. `%LOCALAPPDATA%\RustQ\runtime\qemu`).
    #[default]
    Persistent,
    /// Portable directory next to the RustQ executable (e.g. `<exe_dir>\runtime\qemu`).
    Portable,
}

/// Transparent plan describing a QEMU runtime download before execution.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimeInstallPlan {
    pub version: String,
    pub platform_id: String,
    pub source_name: String,
    pub download_url: String,
    pub sha256: String,
    pub archive_size_bytes: u64,
    pub destination_dir: PathBuf,
    pub expected_binaries: Vec<String>,
    #[serde(default)]
    pub published: bool,
}

/// Progress update emitted during a runtime download/install operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RuntimeInstallStage {
    Downloading {
        downloaded_bytes: u64,
        total_bytes: Option<u64>,
    },
    VerifyingIntegrity,
    Extracting,
    Completed(PathBuf),
}
