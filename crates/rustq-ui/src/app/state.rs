use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use rustq_compat::{CompatResolution, LaunchPlan};
use rustq_core::{
    AcceleratorKind, AppSettings, Architecture, BootOrder, DiskFormat, FirmwareMode,
    GuestOsProfile, IsoDownloadStage, NetworkConfig, QemuDetectionReport, Resolution,
    RuntimeInstallStage, SecurityConfig, VmPreset, VmSpec,
};

use crate::components::Tone;

#[derive(Debug, Clone)]
pub enum EngineScanState {
    Scanning,
    Completed(QemuDetectionReport),
}

#[derive(Debug, Clone)]
pub enum RuntimeActionState {
    Idle,
    Running(RuntimeInstallStage),
    Succeeded(PathBuf),
    Failed(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VmDetailTab {
    General,
    Hardware,
    Storage,
    Snapshots,
    Network,
    Logs,
    Advanced,
}

impl VmDetailTab {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::General => "general",
            Self::Hardware => "hardware",
            Self::Storage => "storage",
            Self::Snapshots => "snapshots",
            Self::Network => "network",
            Self::Logs => "logs",
            Self::Advanced => "advanced",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "general" => Some(Self::General),
            "hardware" => Some(Self::Hardware),
            "storage" => Some(Self::Storage),
            "snapshots" => Some(Self::Snapshots),
            "network" => Some(Self::Network),
            "logs" => Some(Self::Logs),
            "advanced" => Some(Self::Advanced),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SettingsTab {
    #[default]
    General,
    EnginePaths,
    Compatibility,
    Defaults,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ResourcesTab {
    #[default]
    IsoImages,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum IsoViewMode {
    #[default]
    Local,
    Catalog,
}

#[derive(Debug, Clone)]
pub struct IsoActiveDownload {
    pub download_id: u64,
    pub catalog_id: String,
    pub stage: IsoDownloadStage,
    pub cancel: Arc<AtomicBool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LogFilter {
    #[default]
    All,
    WarningsErrors,
    System,
}

#[derive(Debug, Clone)]
pub struct FeedbackNotice {
    pub message: String,
    pub tone: Tone,
}

#[derive(Debug, Clone)]
pub struct ActiveVmLaunch {
    pub plan: LaunchPlan,
    pub resolution: CompatResolution,
    pub started_at: Instant,
    pub user_stopped: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecoveryTrialState {
    Starting,
    Running,
    Failed,
}

#[derive(Debug, Clone)]
pub struct ActiveRecoveryTrial {
    pub vm_id: String,
    pub candidate_label: String,
    pub candidate_spec: VmSpec,
    pub state: RecoveryTrialState,
}

impl ActiveRecoveryTrial {
    pub fn can_commit(&self) -> bool {
        self.state == RecoveryTrialState::Running
    }
}

#[derive(Debug, Clone)]
pub struct VmDraft {
    pub architecture: Architecture,
    pub cpu_cores: u16,
    pub memory_mib: u32,
    pub disk_format: DiskFormat,
    pub disk_size_gib: u32,
    pub iso_path: Option<PathBuf>,
    pub accelerator: AcceleratorKind,
    pub guest_resolution: Resolution,
    pub auto_guest_resolution: bool,
    pub firmware: FirmwareMode,
    pub boot_order: BootOrder,
    pub network: NetworkConfig,
    pub security: SecurityConfig,
    pub active_preset: Option<VmPreset>,
    pub guest_os: GuestOsProfile,
}

impl VmDraft {
    pub fn from_settings(s: &AppSettings, host_arch: Architecture) -> Self {
        Self {
            architecture: host_arch,
            cpu_cores: s.default_cpu_cores,
            memory_mib: s.default_memory_mib,
            disk_format: s.default_disk_format,
            disk_size_gib: s.default_disk_size_gib,
            iso_path: None,
            accelerator: s.preferred_accelerator,
            guest_resolution: s.guest_resolution,
            auto_guest_resolution: s.auto_guest_resolution,
            firmware: FirmwareMode::Bios,
            boot_order: BootOrder::DiskThenIso,
            network: NetworkConfig::default(),
            security: SecurityConfig::default(),
            active_preset: None,
            guest_os: GuestOsProfile::Generic,
        }
    }
}

/// Computes a clean lowercase kebab-case slug for live preview in the Create VM input.
pub fn slugify_preview(name: &str) -> String {
    let mut slug = String::new();
    let mut last_dash = false;
    for ch in name.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash && !slug.is_empty() {
            slug.push('-');
            last_dash = true;
        }
    }
    let trimmed = slug.trim_matches('-').to_string();
    if trimmed.is_empty() {
        "vm-slug".to_string()
    } else {
        trimmed
    }
}
