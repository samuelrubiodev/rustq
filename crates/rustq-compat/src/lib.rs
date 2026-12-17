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
pub use kb::{KbError, KbRegistry};
pub use plan::{
    AuxMediaPlan, AxisDecision, CompatActionKind, CompatDiagnostic, CompatRequest,
    CompatResolution, CpuPlan, DecisionTrace, DevicePlan, DiagnosticSeverity, DisplayBackend,
    FirmwarePlan, LaunchPlan, LaunchReadiness, MachinePlan, PolicyMode, TpmPlan,
};
pub use ports::{
    CompatEngine, CompatServices, HostFactsProvider, IsoInspector, PlannedVmLauncher,
    QemuFactsProber,
};
pub use recovery::{
    AttemptOutcome, MAX_AUTO_ATTEMPTS, RecoveryAttempt, RecoveryCandidate, RecoveryMutation,
    RecoverySession, RecoverySource, SafeToggleFlag, apply_mutation,
};
pub use solver::rank::{
    CandidateRank, RankedCandidate, RejectedCandidate, RejectionReason, ScoreFactor,
};

/// Default pure compatibility engine backed by a validated `KbRegistry`.
#[derive(Debug, Clone)]
pub struct DefaultCompatEngine {
    kb: KbRegistry,
}

impl Default for DefaultCompatEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl DefaultCompatEngine {
    pub fn new() -> Self {
        Self {
            kb: KbRegistry::embedded(),
        }
    }

    pub fn with_kb(kb: KbRegistry) -> Self {
        Self { kb }
    }

    pub fn kb(&self) -> &KbRegistry {
        &self.kb
    }
}

impl CompatEngine for DefaultCompatEngine {
    fn resolve(&self, req: &CompatRequest<'_>) -> CompatResolution {
        solver::solve(&self.kb, req)
    }

    fn diagnose(&self, snapshot: &ExecutionSnapshot<'_>) -> DiagnosisReport {
        diagnostics::diagnose(&self.kb, snapshot)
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
