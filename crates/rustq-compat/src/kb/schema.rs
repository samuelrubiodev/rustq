use rustq_core::{
    AcceleratorKind, Architecture, CpuModelPreset, GuestOsProfile, WhpxIrqchipMode,
};
use serde::{Deserialize, Serialize};

use crate::facts::CpuVendor;
use crate::plan::{CompatActionKind, DiagnosticSeverity};
use crate::recovery::{RecoveryMutation, SafeToggleFlag};

pub const SUPPORTED_KB_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KbDocument {
    pub schema_version: u32,
    #[serde(default)]
    pub min_rustq_version: Option<String>,
    #[serde(default)]
    pub rules: Vec<KbRule>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KbRule {
    pub id: String,
    pub confidence: ConfidenceTier,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub when: Option<Predicate>,
    #[serde(default)]
    pub effects: Vec<RuleEffect>,
    #[serde(default)]
    pub symptom: Option<SymptomSpec>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConfidenceTier {
    Hypothesis,
    Reproduced,
    Confirmed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HostOsMatch {
    Windows,
    Linux,
    Macos,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TopologyKindMatch {
    Uniform,
    Hybrid,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FirmwareTrait {
    RequiresSmm,
    SecureBoot,
    EnrolledMsKeys,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FirmwareDeliveryMatch {
    LegacyBios,
    SplitPflash,
    CombinedBios,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct PlanSymptomFilter {
    #[serde(default)]
    pub accelerator: Option<AcceleratorKind>,
    #[serde(default)]
    pub cpu_models_any: Vec<String>,
    #[serde(default)]
    pub firmware_delivery: Option<FirmwareDeliveryMatch>,
    #[serde(default)]
    pub tpm_enabled: Option<bool>,
    #[serde(default)]
    pub hyperv_enabled: Option<bool>,
    #[serde(default)]
    pub whpx_irqchip_off: Option<bool>,
    #[serde(default)]
    pub guest_arch: Option<Architecture>,
}

/// Serializable TOML hint for Level 3 recovery mapped 1:1 to [`RecoveryMutation`].
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum KbRecoveryHint {
    SetCpuModel {
        model: CpuModelPreset,
    },
    SetWhpxIrqchip {
        mode: WhpxIrqchipMode,
    },
    #[serde(rename = "disable_hyperv_enlightenments")]
    DisableHyperVEnlightenments,
    FallbackStandardUefi,
    SwitchAccelerator {
        accelerator: AcceleratorKind,
    },
    AttachWin11AssistMedia,
    ToggleSafeFlag {
        flag: SafeToggleFlag,
    },
}

impl KbRecoveryHint {
    pub fn to_mutation(&self) -> RecoveryMutation {
        match self {
            Self::SetCpuModel { model } => RecoveryMutation::SetCpuModel(*model),
            Self::SetWhpxIrqchip { mode } => RecoveryMutation::SetWhpxIrqchip(*mode),
            Self::DisableHyperVEnlightenments => RecoveryMutation::DisableHyperVEnlightenments,
            Self::FallbackStandardUefi => RecoveryMutation::FallbackStandardUefi,
            Self::SwitchAccelerator { accelerator } => {
                RecoveryMutation::SwitchAccelerator(*accelerator)
            }
            Self::AttachWin11AssistMedia => RecoveryMutation::AttachWin11AssistMedia,
            Self::ToggleSafeFlag { flag } => RecoveryMutation::ToggleSafeFlag(*flag),
        }
    }
}

/// Declarative runtime symptom signature evaluated by Level 2 diagnostics.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SymptomSpec {
    #[serde(default)]
    pub fatal_stderr_any: Vec<String>,
    #[serde(default)]
    pub stderr_contains_any: Vec<String>,
    #[serde(default)]
    pub stdout_contains_any: Vec<String>,
    #[serde(default)]
    pub exit_codes: Vec<i32>,
    #[serde(default)]
    pub boot_stall_after_secs: Option<u64>,
    #[serde(default)]
    pub plan_requires: Option<PlanSymptomFilter>,
    pub summary_key: String,
    #[serde(default)]
    pub suggested_action: Option<CompatActionKind>,
    #[serde(default)]
    pub suggested_mutations: Vec<KbRecoveryHint>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Predicate {
    All { all: Vec<Predicate> },
    Any { any: Vec<Predicate> },
    Not { not: Box<Predicate> },
    Atom(PredicateAtom),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PredicateAtom {
    Accelerator(AcceleratorKind),
    HostOs(HostOsMatch),
    HostArch(Architecture),
    GuestArch(Architecture),
    GuestOs(GuestOsProfile),
    HostCpuVendor(CpuVendor),
    HostCpuTopology(TopologyKindMatch),
    AcceleratorSupportsSmm(bool),
    QemuSupportsTpmEmulator(bool),
    QemuVersionGte(String),
    QemuVersionLt(String),
    SecureBootRequested(bool),
    TpmRequested(bool),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum RuleEffect {
    ForbidFirmwareTrait {
        trait_name: FirmwareTrait,
        reason_key: String,
    },
    PenalizeCpuModels {
        models: Vec<String>,
        penalty: i16,
        reason_key: String,
    },
    BonusCpuModel {
        model: String,
        bonus: i16,
        reason_key: String,
    },
    StripCpuFlags {
        flags: Vec<String>,
        reason_key: String,
    },
    EmitDiagnostic {
        severity: DiagnosticSeverity,
        summary_key: String,
        #[serde(default)]
        action: Option<CompatActionKind>,
    },
}
