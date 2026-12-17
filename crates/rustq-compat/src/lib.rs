pub mod contract;
pub mod facts;
pub mod guest;
pub mod kb;
pub mod plan;
pub mod ports;
pub mod preflight;
pub mod solver;

pub use contract::AcceleratorContract;
pub use facts::{
    AccelBits, BinaryFingerprint, CpuFeatureBits, CpuTopology, CpuVendor, DeviceBits, DisplayBits,
    FirmwareArtifact, FirmwareDeliveryBits, FirmwareMetaSource, HostCpuFacts, HostFacts,
    HostMemoryFacts, HostOsInfo, IsaLevel, KvmAccessState, ProbeCompleteness, QemuFacts, SemVer,
    SwtpmFacts, TpmBackendBits, TriState,
};
pub use guest::{FirmwarePolicy, GuestRequirements, RtcBase, SecurityRequirement};
pub use kb::{KbError, KbRegistry};
pub use plan::{
    AuxMediaPlan, AxisDecision, CompatActionKind, CompatDiagnostic, CompatRequest,
    CompatResolution, CpuPlan, DecisionTrace, DevicePlan, DiagnosticSeverity, DisplayBackend,
    FirmwarePlan, LaunchPlan, LaunchReadiness, MachinePlan, PolicyMode, TpmPlan,
};
pub use ports::{
    CompatEngine, CompatServices, HostFactsProvider, PlannedVmLauncher, QemuFactsProber,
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
}
