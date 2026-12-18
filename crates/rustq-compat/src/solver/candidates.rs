use crate::plan::{AxisDecision, DecisionTrace};
use crate::solver::rank::{CandidateRank, RankedCandidate, RejectedCandidate};

/// Pairs a surviving candidate value with its deterministic ranking metadata.
#[derive(Debug, Clone)]
pub struct ScoredCandidate<T> {
    pub value: T,
    pub ranked: RankedCandidate,
}

impl<T> ScoredCandidate<T> {
    pub fn new(value: T, ranked: RankedCandidate) -> Self {
        Self { value, ranked }
    }
}

/// Sorts surviving candidates in descending order of `CandidateRank` (best first).
pub fn sort_survivors_by_rank<T>(survivors: &mut [ScoredCandidate<T>]) {
    survivors.sort_by_key(|candidate| std::cmp::Reverse(candidate.ranked.rank));
}

/// Extracts runner-up `RankedCandidate` entries from remaining survivors after removing the winner.
pub fn into_runner_ups<T>(survivors: Vec<ScoredCandidate<T>>) -> Vec<RankedCandidate> {
    survivors.into_iter().map(|c| c.ranked).collect()
}

/// Records an axis decision uniformly in the `DecisionTrace`.
pub fn record_axis_decision(
    trace: &mut DecisionTrace,
    axis: &str,
    selected: Option<String>,
    selected_rank: Option<CandidateRank>,
    runner_ups: Vec<RankedCandidate>,
    rejected: Vec<RejectedCandidate>,
) {
    trace.axes.push(AxisDecision {
        axis: axis.to_string(),
        selected,
        selected_rank,
        runner_ups,
        rejected,
    });
}
