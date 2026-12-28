use rustq_core::Architecture;

use crate::kb::schema::ConfidenceTier;
use crate::plan::{CompatDiagnostic, CompatRequest, DecisionTrace, DiagnosticSeverity};
use crate::solver::candidates::{
    ScoredCandidate, into_runner_ups, record_axis_decision, sort_survivors_by_rank,
};
use crate::solver::rank::{
    CandidateRank, RankedCandidate, RejectedCandidate, RejectionReason, ScoreFactor,
};

/// Axis 2: resolves the base QEMU machine type for the target architecture.
pub fn resolve_machine(
    req: &CompatRequest<'_>,
    diagnostics: &mut Vec<CompatDiagnostic>,
    trace: &mut DecisionTrace,
) -> String {
    let domain: &[(&str, i16, i16)] = match req.spec.architecture {
        Architecture::X86_64 => &[("q35", 100, 2), ("pc", 40, 1)],
        Architecture::Aarch64 => &[("virt", 100, 2)],
    };

    let machines_probed =
        req.qemu.probe_succeeded("-machine help") && !req.qemu.machines.is_empty();

    let mut survivors: Vec<ScoredCandidate<String>> = Vec::new();
    let mut rejected: Vec<RejectedCandidate> = Vec::new();

    for &(name, perf, tie) in domain {
        let mut reasons = Vec::new();
        if machines_probed && !req.qemu.machines.contains(name) {
            reasons.push(RejectionReason::MachineUnsupportedByQemu);
        }

        if reasons.is_empty() {
            let rank = CandidateRank::new(1, 0, perf, tie);
            survivors.push(ScoredCandidate::new(
                name.to_string(),
                RankedCandidate {
                    id: name.to_string(),
                    rank,
                    factors: vec![ScoreFactor {
                        source: "machine_domain".to_string(),
                        delta_stability: 0,
                        delta_performance: perf,
                        reason: "preferred machine type for architecture".to_string(),
                    }],
                },
            ));
        } else {
            rejected.push(RejectedCandidate {
                id: name.to_string(),
                reasons,
            });
        }
    }

    sort_survivors_by_rank(&mut survivors);

    if survivors.is_empty() {
        let rejected_list = rejected
            .iter()
            .map(|r| r.id.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        let available_preview = req
            .qemu
            .machines
            .iter()
            .take(8)
            .cloned()
            .collect::<Vec<_>>()
            .join(", ");
        diagnostics.push(CompatDiagnostic {
            code: "COMPAT-MACHINE-NONE".to_string(),
            severity: DiagnosticSeverity::Blocker,
            confidence: ConfidenceTier::Confirmed,
            summary_key: "compat.machine.none_available".to_string(),
            detail: format!(
                "No compatible QEMU machine survived filtering (rejected: [{rejected_list}]; QEMU reported: [{available_preview}])."
            ),
            action: None,
        });
        record_axis_decision(trace, "machine", None, None, Vec::new(), rejected);
        return domain[0].0.to_string();
    }

    let chosen = survivors.remove(0);
    let selected = chosen.value;
    let selected_rank = Some(chosen.ranked.rank);

    record_axis_decision(
        trace,
        "machine",
        Some(selected.clone()),
        selected_rank,
        into_runner_ups(survivors),
        rejected,
    );

    selected
}
