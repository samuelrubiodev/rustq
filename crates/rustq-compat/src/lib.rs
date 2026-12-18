#![forbid(unsafe_code)]

pub mod contract;
pub mod diagnostics;
pub mod facts;
pub mod guest;
pub mod kb;
pub mod plan;
pub mod ports;
pub mod preflight;
pub mod recovery;
pub mod solver;

use std::sync::RwLock;

use rustq_core::VmSpec;

pub use contract::AcceleratorContract;
pub use diagnostics::{
    CauseCertainty, DiagnosedCause, DiagnosisReport, DiagnosticEvidence, ExecutionSnapshot,
    MAX_LOG_EXCERPT_LINES, diagnose, sanitize_log_line, sanitize_logs_for_issue, split_tagged_logs,
};
pub use facts::{
    AccelBits, BinaryFingerprint, CpuFeatureBits, CpuTopology, CpuVendor, DetectedIsoOs,
    DeviceBits, DisplayBits, FirmwareArtifact, FirmwareDeliveryBits, FirmwareMetaSource,
    HostCpuFacts, HostFacts, HostMemoryFacts, HostOsInfo, IsaLevel, IsoFacts,
    IsoInspectionConfidence, KvmAccessState, ProbeCompleteness, QemuFacts, SemVer, SwtpmFacts,
    TpmBackendBits, TriState,
};
pub use guest::{FirmwarePolicy, GuestRequirements, RtcBase, SecurityRequirement};
pub use kb::schema::SUPPORTED_KB_SCHEMA_VERSION;
pub use kb::{KbError, KbRegistry};
pub use plan::{
    AuxMediaPlan, AxisDecision, CompatActionKind, CompatDiagnostic, CompatRequest,
    CompatResolution, CpuPlan, DecisionTrace, DevicePlan, DiagnosticSeverity, DisplayBackend,
    FirmwarePlan, LaunchPlan, LaunchReadiness, MachinePlan, PolicyMode, TpmPlan,
};
pub use ports::{
    CompatEngine, CompatKbStatus, CompatKbSyncer, CompatServices, HostFactsProvider, IsoInspector,
    PlannedVmLauncher, QemuFactsProber,
};
pub use recovery::{
    AttemptOutcome, MAX_AUTO_ATTEMPTS, RecoveryAttempt, RecoveryCandidate, RecoveryMutation,
    RecoverySession, RecoverySource, SafeToggleFlag, apply_mutation,
};
pub use solver::rank::{
    CandidateRank, RankedCandidate, RejectedCandidate, RejectionReason, ScoreFactor,
};

/// Default pure compatibility engine backed by a hot-reloadable validated `KbRegistry`.
#[derive(Debug)]
pub struct DefaultCompatEngine {
    kb: RwLock<KbRegistry>,
}

impl Default for DefaultCompatEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl DefaultCompatEngine {
    pub fn new() -> Self {
        Self {
            kb: RwLock::new(KbRegistry::embedded()),
        }
    }

    pub fn with_kb(kb: KbRegistry) -> Self {
        Self {
            kb: RwLock::new(kb),
        }
    }

    /// Returns a cloned snapshot of the active knowledge base.
    pub fn kb(&self) -> KbRegistry {
        self.kb
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    /// Hot-reloads the active knowledge base in memory (e.g., after remote `compat-kb` sync).
    pub fn reload_kb(&self, kb: KbRegistry) {
        let mut guard = self
            .kb
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *guard = kb;
    }

    /// Returns the number of active rules in the current knowledge base.
    pub fn kb_rule_count(&self) -> usize {
        self.kb
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .rules()
            .len()
    }
}

impl CompatEngine for DefaultCompatEngine {
    fn resolve(&self, req: &CompatRequest<'_>) -> CompatResolution {
        let guard = self
            .kb
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        solver::solve(&guard, req)
    }

    fn diagnose(&self, snapshot: &ExecutionSnapshot<'_>) -> DiagnosisReport {
        let guard = self
            .kb
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        diagnostics::diagnose(&guard, snapshot)
    }

    fn start_recovery(
        &self,
        baseline_spec: VmSpec,
        diagnosis: &DiagnosisReport,
        resolution: &CompatResolution,
    ) -> RecoverySession {
        RecoverySession::new(baseline_spec, diagnosis, resolution)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_engine_hot_reloads_kb_and_updates_rule_count() {
        let engine = DefaultCompatEngine::new();
        let initial_count = engine.kb_rule_count();
        assert!(initial_count >= 5);

        let extra_toml = r#"
schema_version = 1
min_rustq_version = "0.1.0"

[[rules]]
id = "KB-HOT-RELOAD-TEST"
confidence = "reproduced"
description = "Synthetic hot-reload test rule"
[rules.when]
all = [{ host_os = "linux" }]

[[rules.effects]]
type = "emit_diagnostic"
severity = "info"
summary_key = "compat.test.hot_reload"
"#;
        let extra = KbRegistry::from_toml(extra_toml).expect("valid test KB");
        let merged = KbRegistry::merge_layers(&[engine.kb(), extra]);
        engine.reload_kb(merged);

        assert_eq!(engine.kb_rule_count(), initial_count + 1);
        assert!(
            engine
                .kb()
                .rules()
                .iter()
                .any(|r| r.id == "KB-HOT-RELOAD-TEST")
        );
    }

    #[test]
    fn compat_kb_status_defaults_cleanly() {
        let status = CompatKbStatus::default();
        assert_eq!(status.rule_count, 0);
        assert_eq!(status.schema_version, 0);
        assert!(status.loaded_layers.is_empty());
        assert!(status.last_sync_note.is_none());
    }
}
