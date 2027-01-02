use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::hardware::Architecture;

/// Target location where RustQ stores managed ISO images.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum IsoStorageLocation {
    /// Persistent per-user OS data directory (e.g. `~/.local/share/RustQ/isos`, `%LOCALAPPDATA%\RustQ\isos`).
    #[default]
    Persistent,
    /// Portable directory next to the RustQ executable.
    Portable,
    /// User-selected custom directory.
    Custom,
}

impl IsoStorageLocation {
    pub const ALL: [IsoStorageLocation; 3] = [
        IsoStorageLocation::Persistent,
        IsoStorageLocation::Portable,
        IsoStorageLocation::Custom,
    ];
}

/// Origin of an ISO image entry tracked by RustQ.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IsoImageOrigin {
    /// Discovered automatically inside the managed ISO directory.
    ManagedFolder,
    /// Downloaded from the official catalog into the managed ISO directory.
    ManagedDownload,
    /// Registered as a reference to an external local file without copying it.
    LocalReference,
}

/// Local or indexed ISO image entry exposed to the UI and services.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IsoImageEntry {
    pub id: String,
    pub name: String,
    pub path: PathBuf,
    pub size_bytes: u64,
    pub origin: IsoImageOrigin,
    #[serde(default)]
    pub catalog_id: Option<String>,
    #[serde(default)]
    pub sha256: Option<String>,
    pub exists: bool,
}

/// Official OS image entry defined in the downloadable ISO catalog.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IsoCatalogEntry {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub version: Option<String>,
    pub os_family: String,
    pub architecture: Architecture,
    pub summary: String,
    #[serde(default)]
    pub download_url: Option<String>,
    #[serde(default)]
    pub sha256: Option<String>,
    #[serde(default)]
    pub expected_size_bytes: Option<u64>,
    pub official_page_url: String,
    #[serde(default)]
    pub direct_download: bool,
    #[serde(default)]
    pub resolved_live: bool,
}

/// Progress update emitted during an ISO catalog download operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IsoDownloadStage {
    Starting,
    Downloading {
        downloaded_bytes: u64,
        total_bytes: Option<u64>,
    },
    Verifying,
    Completed(PathBuf),
    Cancelled,
    Failed(String),
}
