use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use rustq_core::{
    AcceleratorKind, Architecture, BootOrder, DiskFormat, ExtraDiskSpec, NetworkConfig, Resolution,
    VmSpec,
};
use serde::{Deserialize, Serialize};

use crate::facts::{HostFacts, IsoFacts, QemuFacts};
use crate::guest::RtcBase;
use crate::kb::schema::ConfidenceTier;
use crate::solver::rank::{CandidateRank, RankedCandidate, RejectedCandidate};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PolicyMode {
    #[default]
    Automatic,
    Strict,
}

#[derive(Debug, Clone)]
pub struct CompatRequest<'a> {
    pub host: &'a HostFacts,
    pub qemu: &'a QemuFacts,
    pub spec: &'a VmSpec,
    pub iso_facts: Option<&'a IsoFacts>,
    pub policy: PolicyMode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LaunchReadiness {
    Ready,
    ReadyWithWarnings,
    ReadyWithAdaptations,
    Blocked,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MachinePlan {
    pub name: String,
    pub smm: bool,
    pub disable_s3: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CpuPlan {
    pub model: String,
    pub enabled_flags: BTreeSet<String>,
    pub disabled_flags: BTreeSet<String>,
    pub properties: BTreeMap<String, String>,
}

impl CpuPlan {
    /// Serializes the CPU plan into a deterministic QEMU `-cpu` argument.
    pub fn to_qemu_arg(&self) -> String {
        let mut parts = vec![self.model.clone()];
        for flag in &self.disabled_flags {
            parts.push(format!("-{flag}"));
        }
        for flag in &self.enabled_flags {
            parts.push(flag.clone());
        }
        for (k, v) in &self.properties {
            parts.push(format!("{k}={v}"));
        }
        parts.join(",")
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "delivery", rename_all = "snake_case")]
pub enum FirmwarePlan {
    LegacyBios,
    SplitPflash {
        firmware_id: String,
        code_path: PathBuf,
        vars_template_path: Option<PathBuf>,
        secure: bool,
    },
    CombinedBios {
        firmware_id: String,
        code_path: PathBuf,
        vars_template_path: Option<PathBuf>,
        secure: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum TpmPlan {
    Disabled,
    SwtpmEmulator {
        device: String,
        swtpm_binary: PathBuf,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AuxMediaPlan {
    Win11UnattendIso {
        bypass_tpm: bool,
        bypass_secboot: bool,
        #[serde(default)]
        bypass_ram: bool,
        #[serde(default)]
        bypass_cpu: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DisplayBackend {
    Cocoa,
    Gtk,
    Sdl,
    None,
}

impl DisplayBackend {
    pub fn qemu_arg(self, zoom_to_fit: bool) -> String {
        match self {
            DisplayBackend::Cocoa => "cocoa".to_string(),
            DisplayBackend::Gtk => {
                if zoom_to_fit {
                    "gtk,zoom-to-fit=on".to_string()
                } else {
                    "gtk".to_string()
                }
            }
            DisplayBackend::Sdl => "sdl".to_string(),
            DisplayBackend::None => "none".to_string(),
        }
    }
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DevicePlan {
    pub gpu_device: String,
    pub display_backend: DisplayBackend,
    pub zoom_to_fit: bool,
    pub guest_resolution: Resolution,
    pub network: NetworkConfig,
    pub rtc_base: RtcBase,
    #[serde(default = "default_true")]
    pub usb_controller: bool,
    #[serde(default = "default_true")]
    pub usb_tablet: bool,
    #[serde(default = "default_true")]
    pub usb_kbd: bool,
    #[serde(default)]
    pub clipboard_vdagent: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LaunchPlan {
    pub vm_id: String,
    pub vm_name: String,
    pub architecture: Architecture,
    pub accelerator: AcceleratorKind,
    pub whpx_irqchip_off: bool,
    pub machine: MachinePlan,
    pub cpu: CpuPlan,
    pub firmware: FirmwarePlan,
    pub tpm: TpmPlan,
    pub auxiliary_media: Vec<AuxMediaPlan>,
    pub devices: DevicePlan,
    pub cpu_cores: u16,
    pub memory_mib: u32,
    pub disk_path: PathBuf,
    pub disk_format: DiskFormat,
    pub extra_disks: Vec<ExtraDiskSpec>,
    pub iso_path: Option<PathBuf>,
    pub boot_order: BootOrder,
    pub extra_args: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiagnosticSeverity {
    Info,
    Adaptation,
    Warning,
    Blocker,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompatActionKind {
    AttachWin11Assist,
    EnableWhpxGuide,
    FixKvmPermissionsGuide,
    FallbackStandardUefi,
    SwitchToTcg,
    SwitchToWestmere,
    DisableHyperV,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompatDiagnostic {
    pub code: String,
    pub severity: DiagnosticSeverity,
    pub confidence: ConfidenceTier,
    pub summary_key: String,
    pub detail: String,
    pub action: Option<CompatActionKind>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AxisDecision {
    pub axis: String,
    pub selected: Option<String>,
    pub selected_rank: Option<CandidateRank>,
    pub runner_ups: Vec<RankedCandidate>,
    pub rejected: Vec<RejectedCandidate>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct DecisionTrace {
    pub axes: Vec<AxisDecision>,
    pub matched_rules: Vec<String>,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompatResolution {
    pub readiness: LaunchReadiness,
    pub plan: LaunchPlan,
    pub diagnostics: Vec<CompatDiagnostic>,
    pub trace: DecisionTrace,
}
