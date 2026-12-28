use rustq_core::{AcceleratorKind, WhpxIrqchipMode};

use crate::contract::AcceleratorContract;
use crate::facts::AcceleratorAvailability;
use crate::kb::schema::ConfidenceTier;
use crate::plan::{
    CompatActionKind, CompatDiagnostic, CompatRequest, DecisionTrace, DiagnosticSeverity,
    PolicyMode,
};
use crate::solver::candidates::{
    ScoredCandidate, into_runner_ups, record_axis_decision, sort_survivors_by_rank,
};
use crate::solver::rank::{
    CandidateRank, RankedCandidate, RejectedCandidate, RejectionReason, ScoreFactor,
};

const ACCELERATOR_DOMAIN: [AcceleratorKind; 4] = [
    AcceleratorKind::Kvm,
    AcceleratorKind::Whpx,
    AcceleratorKind::Hvf,
    AcceleratorKind::Tcg,
];

/// Axis 1: resolves the QEMU accelerator and WHPX irqchip override.
pub fn resolve_accelerator(
    req: &CompatRequest<'_>,
    diagnostics: &mut Vec<CompatDiagnostic>,
    trace: &mut DecisionTrace,
) -> (AcceleratorKind, bool) {
    let mut survivors: Vec<ScoredCandidate<AcceleratorKind>> = Vec::new();
    let mut rejected: Vec<RejectedCandidate> = Vec::new();

    let accel_probe_ok = req.qemu.probe_succeeded("-accel help");

    for (idx, kind) in ACCELERATOR_DOMAIN.iter().copied().enumerate() {
        let contract = AcceleratorContract::for_kind(kind);
        let mut reasons = Vec::new();

        if accel_probe_ok && !req.qemu.accelerators.supports(kind) {
            reasons.push(RejectionReason::AcceleratorUnsupportedByQemu);
        }

        let host_probe = req.host.accelerators.iter().find(|p| p.kind == kind);
        let mut unknown_reason: Option<String> = None;
        match host_probe {
            Some(probe) => match &probe.availability {
                AcceleratorAvailability::Available => {}
                AcceleratorAvailability::Unknown { reason } => {
                    unknown_reason = Some(reason.clone());
                }
                AcceleratorAvailability::Unavailable { reason }
                | AcceleratorAvailability::PermissionDenied { reason } => {
                    reasons.push(RejectionReason::AcceleratorUnavailableOnHost {
                        reason: reason.clone(),
                    });
                }
            },
            None => {
                reasons.push(RejectionReason::AcceleratorUnavailableOnHost {
                    reason: "not reported by host platform".to_string(),
                });
            }
        }

        if contract.requires_same_arch && req.host.arch != req.spec.architecture {
            reasons.push(RejectionReason::CrossArchRequiresEmulation);
        }

        if reasons.is_empty() {
            let tie = (ACCELERATOR_DOMAIN.len() - idx) as i16;
            let mut factors = vec![ScoreFactor {
                source: "contract".to_string(),
                delta_stability: 0,
                delta_performance: contract.performance_score,
                reason: "accelerator contract performance baseline".to_string(),
            }];
            let stability = if let Some(ref reason) = unknown_reason {
                factors.push(ScoreFactor {
                    source: "host_probe".to_string(),
                    delta_stability: -10,
                    delta_performance: 0,
                    reason: format!("host accelerator availability unverified: {reason}"),
                });
                -10
            } else {
                0
            };
            let rank = CandidateRank::new(1, stability, contract.performance_score, tie);
            survivors.push(ScoredCandidate::new(
                kind,
                RankedCandidate {
                    id: accel_label(kind).to_string(),
                    rank,
                    factors,
                },
            ));
        } else {
            rejected.push(RejectedCandidate {
                id: accel_label(kind).to_string(),
                reasons,
            });
        }
    }

    sort_survivors_by_rank(&mut survivors);

    let pinned = if req.spec.accelerator == AcceleratorKind::Auto {
        None
    } else {
        Some(req.spec.accelerator)
    };

    let selected_candidate = if let Some(pinned_kind) = pinned {
        if let Some(pos) = survivors.iter().position(|c| c.value == pinned_kind) {
            Some(survivors.remove(pos))
        } else {
            let unsat = rejected
                .iter()
                .find(|r| r.id == accel_label(pinned_kind))
                .map(|r| format!("{:?}", r.reasons))
                .unwrap_or_else(|| "rejected".to_string());
            let severity = match req.policy {
                PolicyMode::Automatic => DiagnosticSeverity::Adaptation,
                PolicyMode::Strict => DiagnosticSeverity::Blocker,
            };
            diagnostics.push(CompatDiagnostic {
                code: "COMPAT-ACCEL-PINNED".to_string(),
                severity,
                confidence: ConfidenceTier::Confirmed,
                summary_key: "compat.accel.pinned_unavailable".to_string(),
                detail: format!(
                    "Requested accelerator '{}' is unavailable ({unsat}).",
                    accel_label(pinned_kind)
                ),
                action: Some(CompatActionKind::SwitchToTcg),
            });
            if survivors.is_empty() {
                None
            } else {
                Some(survivors.remove(0))
            }
        }
    } else if survivors.is_empty() {
        None
    } else {
        Some(survivors.remove(0))
    };

    let (selected_kind, selected_rank) = match selected_candidate {
        Some(candidate) => (candidate.value, Some(candidate.ranked.rank)),
        None => {
            diagnostics.push(CompatDiagnostic {
                code: "COMPAT-ACCEL-NONE".to_string(),
                severity: DiagnosticSeverity::Blocker,
                confidence: ConfidenceTier::Confirmed,
                summary_key: "compat.accel.none_available".to_string(),
                detail: "No compatible accelerator survived filtering; falling back to TCG."
                    .to_string(),
                action: Some(CompatActionKind::SwitchToTcg),
            });
            (AcceleratorKind::Tcg, None)
        }
    };

    if let Some(AcceleratorAvailability::Unknown { reason }) = req
        .host
        .accelerators
        .iter()
        .find(|p| p.kind == selected_kind)
        .map(|p| &p.availability)
    {
        diagnostics.push(CompatDiagnostic {
            code: "COMPAT-ACCEL-UNVERIFIED".to_string(),
            severity: DiagnosticSeverity::Warning,
            confidence: ConfidenceTier::Reproduced,
            summary_key: "compat.accel.availability_unverified".to_string(),
            detail: format!(
                "Host availability of accelerator '{}' could not be verified ({reason}).",
                accel_label(selected_kind)
            ),
            action: None,
        });
    }

    if req.host.arch != req.spec.architecture && selected_kind == AcceleratorKind::Tcg {
        diagnostics.push(CompatDiagnostic {
            code: "COMPAT-CROSS-ARCH-TCG".to_string(),
            severity: DiagnosticSeverity::Adaptation,
            confidence: ConfidenceTier::Confirmed,
            summary_key: "compat.accel.cross_arch_tcg".to_string(),
            detail: format!(
                "Guest architecture {:?} differs from host {:?}; using software TCG emulation.",
                req.spec.architecture, req.host.arch
            ),
            action: None,
        });
    }

    record_axis_decision(
        trace,
        "accelerator",
        Some(accel_label(selected_kind).to_string()),
        selected_rank,
        into_runner_ups(survivors),
        rejected,
    );

    let whpx_irqchip_off = selected_kind == AcceleratorKind::Whpx
        && req.spec.qemu_tuning.whpx_irqchip == WhpxIrqchipMode::Off;

    (selected_kind, whpx_irqchip_off)
}

pub fn accel_label(kind: AcceleratorKind) -> &'static str {
    match kind {
        AcceleratorKind::Kvm => "kvm",
        AcceleratorKind::Whpx => "whpx",
        AcceleratorKind::Hvf => "hvf",
        AcceleratorKind::Tcg => "tcg",
        AcceleratorKind::Auto => "auto",
    }
}
