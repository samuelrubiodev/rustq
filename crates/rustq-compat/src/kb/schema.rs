use rustq_core::{AcceleratorKind, Architecture, GuestOsProfile};
use serde::{Deserialize, Serialize};

use crate::facts::CpuVendor;
use crate::plan::{CompatActionKind, DiagnosticSeverity};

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
    pub when: Predicate,
    pub effects: Vec<RuleEffect>,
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
