use serde::{Deserialize, Serialize};

use crate::facts::IsaLevel;

/// Lexicographic candidate rank: fidelity > stability > performance > deterministic tie-breaker.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct CandidateRank {
    pub fidelity_tier: i8,
    pub stability_score: i16,
    pub performance_score: i16,
    pub tie_breaker: i16,
}

impl CandidateRank {
    pub const fn new(
        fidelity_tier: i8,
        stability_score: i16,
        performance_score: i16,
        tie_breaker: i16,
    ) -> Self {
        Self {
            fidelity_tier,
            stability_score,
            performance_score,
            tie_breaker,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScoreFactor {
    pub source: String,
    pub delta_stability: i16,
    pub delta_performance: i16,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RankedCandidate {
    pub id: String,
    pub rank: CandidateRank,
    pub factors: Vec<ScoreFactor>,
}

/// Structured Unsat Core rejection reasons accumulated without short-circuiting.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RejectionReason {
    AcceleratorUnavailableOnHost {
        reason: String,
    },
    AcceleratorUnsupportedByQemu,
    CrossArchRequiresEmulation,
    MachineUnsupportedByQemu,
    NoCompatibleDeliveryMode,
    AcceleratorLacksSmm {
        rule_id: Option<String>,
    },
    ForbiddenByKbRule {
        rule_id: String,
        reason_key: String,
    },
    QemuMissingTpmEmulator {
        rule_id: Option<String>,
    },
    QemuMissingTpmDevice {
        device: String,
    },
    SwtpmBinaryMissing,
    CpuModelUnsupportedByQemu,
    AcceleratorLacksHostPassthrough,
    ExceedsHostIsaCeiling {
        model_isa: IsaLevel,
        host_isa: IsaLevel,
    },
    BelowGuestMinIsa {
        required: IsaLevel,
        actual: IsaLevel,
    },
    PinnedByUserMismatch,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RejectedCandidate {
    pub id: String,
    pub reasons: Vec<RejectionReason>,
}
