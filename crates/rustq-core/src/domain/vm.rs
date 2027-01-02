use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::error::{CoreError, CoreResult};

use super::hardware::{
    AcceleratorKind, Architecture, BootOrder, DiskFormat, FirmwareMode, NetworkConfig, NicModel,
    QemuTuningConfig, SecurityConfig,
};
use super::preferences::{DisplayWindowMode, Resolution};

fn default_true() -> bool {
    true
}

fn default_clipboard_sharing() -> bool {
    true
}

/// Persistent guest operating system profile used by compatibility and preset layers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum GuestOsProfile {
    Windows11,
    Windows10,
    LinuxModern,
    LinuxLegacy,
    Bsd,
    #[default]
    Generic,
}

/// Quick creation profile that pre-populates recommended VM hardware defaults.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VmPreset {
    LinuxDesktop,
    LinuxServer,
    Windows,
    LightLab,
}

/// Recommended hardware and firmware values computed for a `VmPreset`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VmPresetValues {
    pub cpu_cores: u16,
    pub memory_mib: u32,
    pub disk_size_gib: u32,
    pub firmware: FirmwareMode,
    pub nic_model: NicModel,
    pub guest_resolution: Resolution,
    pub auto_guest_resolution: bool,
    pub hyperv_enlightenments: bool,
}

impl VmPreset {
    pub const ALL: [VmPreset; 4] = [
        VmPreset::LinuxDesktop,
        VmPreset::LinuxServer,
        VmPreset::Windows,
        VmPreset::LightLab,
    ];

    /// Maps a quick creation preset to its persistent [`GuestOsProfile`].
    pub fn guest_os_profile(self) -> GuestOsProfile {
        match self {
            VmPreset::Windows => GuestOsProfile::Windows11,
            VmPreset::LinuxDesktop | VmPreset::LinuxServer | VmPreset::LightLab => {
                GuestOsProfile::LinuxModern
            }
        }
    }

    /// Computes sensible resource defaults clamped to the host machine's capabilities.
    pub fn defaults_for_host(self, host_cpus: u16, host_ram_gib: Option<u32>) -> VmPresetValues {
        let max_cpus = host_cpus.clamp(1, 128);
        let max_ram_gib = host_ram_gib.unwrap_or(16).clamp(2, 256);

        match self {
            VmPreset::LinuxDesktop => VmPresetValues {
                cpu_cores: 4.min(max_cpus),
                memory_mib: 4.min(max_ram_gib) * 1024,
                disk_size_gib: 40,
                firmware: FirmwareMode::Uefi,
                nic_model: NicModel::VirtioNet,
                guest_resolution: Resolution::new(1920, 1080),
                auto_guest_resolution: true,
                hyperv_enlightenments: false,
            },
            VmPreset::LinuxServer => VmPresetValues {
                cpu_cores: 2.min(max_cpus),
                memory_mib: 2.min(max_ram_gib) * 1024,
                disk_size_gib: 24,
                firmware: FirmwareMode::Bios,
                nic_model: NicModel::VirtioNet,
                guest_resolution: Resolution::new(1280, 720),
                auto_guest_resolution: true,
                hyperv_enlightenments: false,
            },
            VmPreset::Windows => VmPresetValues {
                cpu_cores: 4.min(max_cpus),
                memory_mib: 8.min(max_ram_gib) * 1024,
                disk_size_gib: 64,
                firmware: FirmwareMode::Uefi,
                nic_model: NicModel::E1000,
                guest_resolution: Resolution::new(1920, 1080),
                auto_guest_resolution: true,
                hyperv_enlightenments: true,
            },
            VmPreset::LightLab => VmPresetValues {
                cpu_cores: 2.min(max_cpus),
                memory_mib: 2.min(max_ram_gib) * 1024,
                disk_size_gib: 16,
                firmware: FirmwareMode::Bios,
                nic_model: NicModel::E1000,
                guest_resolution: Resolution::new(1280, 720),
                auto_guest_resolution: true,
                hyperv_enlightenments: false,
            },
        }
    }
}

/// Converts a human-readable VM name into a safe, portable filesystem identifier.
pub fn slugify_vm_id(name: &str) -> String {
    let mut slug = String::new();
    let mut last_was_dash = false;

    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            last_was_dash = false;
        } else if !last_was_dash && !slug.is_empty() {
            slug.push('-');
            last_was_dash = true;
        }
    }

    let trimmed = slug.trim_matches('-').to_string();
    if trimmed.is_empty() {
        "vm".to_string()
    } else {
        trimmed
    }
}

/// Lifecycle status of a managed virtual machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VmStatus {
    Stopped,
    Starting,
    Running,
    Paused,
    Error,
}

/// Live execution state of a virtual machine reported via QMP or process tracking.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VmRunState {
    Stopped,
    Running,
    Paused,
}

/// Runtime metadata for a live QEMU process started by RustQ.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VmProcessInfo {
    pub vm_id: String,
    pub pid: u32,
    pub qmp_port: Option<u16>,
    pub vnc_port: Option<u16>,
    pub display_mode: DisplayWindowMode,
}

/// Secondary virtual data disk attached to a virtual machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtraDiskSpec {
    pub path: PathBuf,
    pub format: DiskFormat,
    pub size_gib: u32,
}

/// Internal snapshot entry stored inside a `qcow2` virtual disk.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VmSnapshot {
    pub id: String,
    pub tag: String,
    pub vm_size: String,
    pub date: String,
    pub vm_clock: String,
}

/// Real virtual disk metadata returned by `qemu-img info --output=json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiskInfo {
    pub format: String,
    pub virtual_size_bytes: u64,
    pub actual_size_bytes: u64,
    pub backing_filename: Option<String>,
    pub dirty_flag: bool,
}

/// Formats a byte count into a concise human-readable binary unit string (KiB, MiB, GiB).
pub fn format_bytes_human(bytes: u64) -> String {
    const KIB: f64 = 1024.0;
    const MIB: f64 = KIB * 1024.0;
    const GIB: f64 = MIB * 1024.0;
    let b = bytes as f64;
    if b >= GIB {
        format!("{:.2} GiB", b / GIB)
    } else if b >= MIB {
        format!("{:.1} MiB", b / MIB)
    } else if b >= KIB {
        format!("{:.0} KiB", b / KIB)
    } else {
        format!("{bytes} B")
    }
}

/// User-submitted parameters for creating a new virtual machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreateVmRequest {
    pub name: String,
    pub architecture: Architecture,
    pub cpu_cores: u16,
    pub memory_mib: u32,
    pub disk_format: DiskFormat,
    pub disk_size_gib: u32,
    pub iso_path: Option<PathBuf>,
    pub accelerator: AcceleratorKind,
    pub guest_resolution: Resolution,
    pub auto_guest_resolution: bool,
    pub storage_dir: PathBuf,
    pub firmware: FirmwareMode,
    pub boot_order: BootOrder,
    pub network: NetworkConfig,
    pub security: SecurityConfig,
    pub guest_os: GuestOsProfile,
}

impl CreateVmRequest {
    /// Validates the creation request and builds a concrete `VmSpec` with resolved disk path.
    pub fn into_spec(&self) -> CoreResult<VmSpec> {
        let trimmed_name = self.name.trim();
        if trimmed_name.is_empty() {
            return Err(CoreError::Validation("VM name cannot be empty".into()));
        }

        let id = slugify_vm_id(trimmed_name);
        let disk_filename = format!("disk.{}", self.disk_format.as_str());
        let disk_path = self.storage_dir.join(&id).join(disk_filename);

        let spec = VmSpec {
            id,
            name: trimmed_name.to_string(),
            architecture: self.architecture,
            cpu_cores: self.cpu_cores,
            memory_mib: self.memory_mib,
            disk_path,
            disk_format: self.disk_format,
            disk_size_gib: self.disk_size_gib,
            iso_path: self.iso_path.clone(),
            accelerator: self.accelerator,
            guest_resolution: self.guest_resolution,
            auto_guest_resolution: self.auto_guest_resolution,
            clipboard_sharing: default_clipboard_sharing(),
            extra_disks: Vec::new(),
            firmware: self.firmware,
            boot_order: self.boot_order,
            network: self.network.clone(),
            qemu_tuning: QemuTuningConfig::default(),
            security: self.security,
            guest_os: self.guest_os,
        };
        spec.validate()?;
        Ok(spec)
    }
}

/// Specification for a virtual machine persisted in `vm.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VmSpec {
    pub id: String,
    pub name: String,
    pub architecture: Architecture,
    pub cpu_cores: u16,
    pub memory_mib: u32,
    pub disk_path: PathBuf,
    pub disk_format: DiskFormat,
    pub disk_size_gib: u32,
    pub iso_path: Option<PathBuf>,
    pub accelerator: AcceleratorKind,
    pub guest_resolution: Resolution,
    #[serde(default = "default_true")]
    pub auto_guest_resolution: bool,
    #[serde(default = "default_clipboard_sharing")]
    pub clipboard_sharing: bool,
    #[serde(default)]
    pub extra_disks: Vec<ExtraDiskSpec>,
    #[serde(default)]
    pub firmware: FirmwareMode,
    #[serde(default)]
    pub boot_order: BootOrder,
    #[serde(default)]
    pub network: NetworkConfig,
    #[serde(default)]
    pub qemu_tuning: QemuTuningConfig,
    #[serde(default)]
    pub security: SecurityConfig,
    #[serde(default)]
    pub guest_os: GuestOsProfile,
}

impl VmSpec {
    pub fn validate(&self) -> CoreResult<()> {
        if self.id.trim().is_empty()
            || self.id.contains('/')
            || self.id.contains('\\')
            || self.id.contains("..")
        {
            return Err(CoreError::Validation(format!(
                "invalid VM id '{}'",
                self.id
            )));
        }
        if self.name.trim().is_empty() {
            return Err(CoreError::Validation("VM name cannot be empty".into()));
        }
        if self.cpu_cores == 0 || self.cpu_cores > 128 {
            return Err(CoreError::Validation(format!(
                "CPU cores must be between 1 and 128, got {}",
                self.cpu_cores
            )));
        }
        if self.memory_mib < 256 || self.memory_mib > 262_144 {
            return Err(CoreError::Validation(format!(
                "Memory must be between 256 MiB and 262144 MiB, got {}",
                self.memory_mib
            )));
        }
        if self.disk_size_gib == 0 || self.disk_size_gib > 16_384 {
            return Err(CoreError::Validation(format!(
                "Disk size must be between 1 GiB and 16384 GiB, got {}",
                self.disk_size_gib
            )));
        }
        self.guest_resolution
            .validate("guest resolution", 640, 480)?;
        for extra in &self.extra_disks {
            if extra.size_gib == 0 || extra.size_gib > 16_384 {
                return Err(CoreError::Validation(format!(
                    "Extra disk size must be between 1 GiB and 16384 GiB, got {}",
                    extra.size_gib
                )));
            }
            if extra.path.as_os_str().is_empty() {
                return Err(CoreError::Validation(
                    "Extra disk path cannot be empty".into(),
                ));
            }
        }
        if self.security.secure_boot && self.firmware != FirmwareMode::Uefi {
            return Err(CoreError::Validation(
                "Secure Boot requires UEFI (OVMF) firmware".into(),
            ));
        }
        self.network.validate()?;
        Ok(())
    }
}
