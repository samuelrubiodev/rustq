use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::error::{CoreError, CoreResult};

use super::hardware::{AcceleratorKind, Architecture};

/// Supported UI languages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum AppLanguage {
    #[default]
    Es,
    En,
}

impl AppLanguage {
    pub const ALL: [AppLanguage; 2] = [AppLanguage::Es, AppLanguage::En];

    pub fn code(self) -> &'static str {
        match self {
            AppLanguage::Es => "es",
            AppLanguage::En => "en",
        }
    }

    pub fn native_name(self) -> &'static str {
        match self {
            AppLanguage::Es => "Español",
            AppLanguage::En => "English",
        }
    }
}

/// Application visual theme preference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    Light,
    Dark,
    #[default]
    Auto,
}

impl ThemeMode {
    pub const ALL: [ThemeMode; 3] = [ThemeMode::Light, ThemeMode::Dark, ThemeMode::Auto];
}

/// Where the guest VM graphical console is presented when running.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DisplayWindowMode {
    /// QEMU runs headless (`-display none`) and the console is rendered and controlled inside RustQ.
    #[default]
    Embedded,
    /// QEMU opens its native host window (`sdl`/`gtk`/`cocoa`) alongside the embedded preview.
    ExternalQemu,
}

/// Resolution used for either the desktop window or the guest display.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Resolution {
    pub width: u32,
    pub height: u32,
}

impl Resolution {
    pub const fn new(width: u32, height: u32) -> Self {
        Self { width, height }
    }

    pub fn label(self) -> String {
        format!("{} × {}", self.width, self.height)
    }

    pub fn validate(self, context: &str, min_width: u32, min_height: u32) -> CoreResult<()> {
        if self.width < min_width || self.height < min_height {
            return Err(CoreError::Validation(format!(
                "{context} must be at least {min_width}x{min_height}, got {}x{}",
                self.width, self.height
            )));
        }
        if self.width > 7680 || self.height > 4320 {
            return Err(CoreError::Validation(format!(
                "{context} exceeds maximum supported dimensions (7680x4320)"
            )));
        }
        Ok(())
    }
}

/// Curated window resolution presets for desktop startup.
pub const WINDOW_RESOLUTION_PRESETS: [Resolution; 4] = [
    Resolution::new(1120, 720),
    Resolution::new(1280, 800),
    Resolution::new(1440, 900),
    Resolution::new(1600, 960),
];

/// Curated guest display resolution presets (distinct from desktop window resolution).
pub const GUEST_RESOLUTION_PRESETS: [Resolution; 4] = [
    Resolution::new(1280, 720),
    Resolution::new(1440, 900),
    Resolution::new(1920, 1080),
    Resolution::new(2560, 1440),
];

/// Execution mode for configuration and runtime storage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StorageMode {
    Portable,
    Standard,
}

/// Concrete directories resolved by the platform layer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppDirectories {
    pub mode: StorageMode,
    pub config_dir: PathBuf,
    pub data_dir: PathBuf,
    pub machines_dir: PathBuf,
    pub isos_dir: PathBuf,
    pub runtime_dir: PathBuf,
    pub settings_file: PathBuf,
}

/// Host hardware and virtualization capabilities probed by the platform layer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostCapabilities {
    pub os_name: String,
    pub arch: String,
    pub logical_cpus: u16,
    pub total_memory_mib: Option<u64>,
    pub available_accelerators: Vec<AcceleratorKind>,
    pub cpu_model: Option<String>,
    /// Optional actionable diagnostic when a native hypervisor (e.g. `/dev/kvm`, HVF) is unavailable or lacks permissions.
    pub hypervisor_note: Option<String>,
}

impl HostCapabilities {
    /// Returns the native guest architecture matching this host CPU (`aarch64` on ARM64, otherwise `x86_64`).
    pub fn default_architecture(&self) -> Architecture {
        if self.arch.eq_ignore_ascii_case("aarch64") || self.arch.eq_ignore_ascii_case("arm64") {
            Architecture::Aarch64
        } else {
            Architecture::X86_64
        }
    }

    /// Returns detected host RAM rounded to the nearest whole GiB (minimum 1 GiB).
    pub fn total_memory_gib(&self) -> Option<u32> {
        self.total_memory_mib
            .map(|mib| ((mib + 512) / 1024).max(1).min(u32::MAX as u64) as u32)
    }

    /// Returns quick vCPU preset stops tailored to this host's logical CPU count.
    pub fn cpu_presets(&self) -> Vec<u32> {
        let max_cpu = u32::from(self.logical_cpus).clamp(1, 128);
        if max_cpu <= 4 {
            return (1..=max_cpu).collect();
        }
        let candidates: &[u32] = if max_cpu <= 16 {
            &[1, 2, 4, 6, 8, 12, 16]
        } else if max_cpu <= 32 {
            &[1, 2, 4, 8, 12, 16, 24, 32]
        } else {
            &[1, 2, 4, 8, 16, 32, 64, 96, 128]
        };
        let mut stops: Vec<u32> = candidates
            .iter()
            .copied()
            .filter(|&c| c <= max_cpu)
            .collect();
        if stops.last().copied() != Some(max_cpu) {
            stops.push(max_cpu);
        }
        stops
    }

    /// Returns quick RAM preset stops (in GiB) tailored to this host's installed memory.
    pub fn ram_presets_gib(&self) -> Vec<u32> {
        let max_gib = self.total_memory_gib().unwrap_or(32).clamp(2, 256);
        let candidates: &[u32] = if max_gib <= 8 {
            &[1, 2, 4, 6, 8]
        } else if max_gib <= 16 {
            &[1, 2, 4, 8, 12, 16]
        } else if max_gib <= 32 {
            &[1, 2, 4, 8, 16, 24, 32]
        } else if max_gib <= 64 {
            &[2, 4, 8, 16, 32, 48, 64]
        } else {
            &[4, 8, 16, 32, 64, 128, 256]
        };
        let mut stops: Vec<u32> = candidates
            .iter()
            .copied()
            .filter(|&g| g <= max_gib)
            .collect();
        if stops.last().copied() != Some(max_gib) {
            stops.push(max_gib);
        }
        stops
    }
}
