use rustq_core::{Architecture, CpuModelPreset};

use crate::contract::AcceleratorContract;
use crate::guest::GuestRequirements;
use crate::kb::schema::ConfidenceTier;
use crate::plan::{
    CompatDiagnostic, CompatRequest, CpuPlan, DecisionTrace, DiagnosticSeverity, PolicyMode,
};
use crate::solver::candidates::{
    ScoredCandidate, into_runner_ups, record_axis_decision, sort_survivors_by_rank,
};
use crate::solver::constraints::ActiveKbEffects;
use crate::solver::cpu_algebra::compose_cpu_plan;
use crate::solver::cpu_catalog::{CPU_CATALOG, CpuCatalogEntry, catalog_for_arch};
use crate::solver::rank::{
    CandidateRank, RankedCandidate, RejectedCandidate, RejectionReason, ScoreFactor,
};

/// Axis 5: resolves the CPU model and composes CPU flags via `cpu_algebra`.
pub fn resolve_cpu(
    req: &CompatRequest<'_>,
    contract: &AcceleratorContract,
    guest: &GuestRequirements,
    kb_effects: &ActiveKbEffects,
    diagnostics: &mut Vec<CompatDiagnostic>,
    trace: &mut DecisionTrace,
) -> CpuPlan {
    let mut survivors: Vec<ScoredCandidate<&'static CpuCatalogEntry>> = Vec::new();
    let mut rejected: Vec<RejectedCandidate> = Vec::new();

    for entry in catalog_for_arch(req.spec.architecture) {
        let mut reasons = Vec::new();

        if req.qemu.probe_succeeded("-cpu help")
            && !req.qemu.cpu_models.is_empty()
            && !req.qemu.cpu_models.contains(entry.qemu_name)
        {
            reasons.push(RejectionReason::CpuModelUnsupportedByQemu);
        }

        if entry.is_passthrough && !contract.supports_host_cpu_passthrough {
            reasons.push(RejectionReason::AcceleratorLacksHostPassthrough);
        }

        if req.spec.architecture == Architecture::X86_64 {
            let model_isa = entry.effective_isa(req.host, contract);
            if contract.enforces_host_isa_ceiling
                && !entry.is_passthrough
                && model_isa > req.host.cpu.isa_level
            {
                reasons.push(RejectionReason::ExceedsHostIsaCeiling {
                    model_isa,
                    host_isa: req.host.cpu.isa_level,
                });
            }
            if model_isa < guest.min_x86_isa {
                reasons.push(RejectionReason::BelowGuestMinIsa {
                    required: guest.min_x86_isa,
                    actual: model_isa,
                });
            }
        }

        if reasons.is_empty() {
            let mut stability: i16 = 0;
            let mut factors = vec![ScoreFactor {
                source: "cpu_catalog".to_string(),
                delta_stability: 0,
                delta_performance: entry.base_perf,
                reason: "catalog baseline performance".to_string(),
            }];

            for (model, penalty, rule_id, reason_key) in &kb_effects.cpu_penalties {
                if model == entry.qemu_name {
                    stability = stability.saturating_sub(*penalty);
                    factors.push(ScoreFactor {
                        source: rule_id.clone(),
                        delta_stability: -*penalty,
                        delta_performance: 0,
                        reason: reason_key.clone(),
                    });
                }
            }
            for (model, bonus, rule_id, reason_key) in &kb_effects.cpu_bonuses {
                if model == entry.qemu_name {
                    stability = stability.saturating_add(*bonus);
                    factors.push(ScoreFactor {
                        source: rule_id.clone(),
                        delta_stability: *bonus,
                        delta_performance: 0,
                        reason: reason_key.clone(),
                    });
                }
            }

            let rank = CandidateRank::new(1, stability, entry.base_perf, entry.tie);
            survivors.push(ScoredCandidate::new(
                entry,
                RankedCandidate {
                    id: entry.qemu_name.to_string(),
                    rank,
                    factors,
                },
            ));
        } else {
            rejected.push(RejectedCandidate {
                id: entry.qemu_name.to_string(),
                reasons,
            });
        }
    }

    sort_survivors_by_rank(&mut survivors);

    let pinned_preset = if req.spec.qemu_tuning.cpu_model == CpuModelPreset::Auto {
        None
    } else {
        Some(req.spec.qemu_tuning.cpu_model)
    };

    let selected_candidate = if let Some(preset) = pinned_preset {
        if let Some(pos) = survivors
            .iter()
            .position(|c| c.value.preset == Some(preset))
        {
            Some(survivors.remove(pos))
        } else {
            let pinned_name = CPU_CATALOG
                .iter()
                .find(|e| e.arch == req.spec.architecture && e.preset == Some(preset))
                .map(|e| e.qemu_name)
                .unwrap_or("unknown");
            let unsat = rejected
                .iter()
                .find(|r| r.id == pinned_name)
                .map(|r| format!("{:?}", r.reasons))
                .unwrap_or_else(|| "rejected".to_string());
            diagnostics.push(CompatDiagnostic {
                code: "COMPAT-CPU-PINNED-REJECTED".to_string(),
                severity: match req.policy {
                    PolicyMode::Automatic => DiagnosticSeverity::Adaptation,
                    PolicyMode::Strict => DiagnosticSeverity::Blocker,
                },
                confidence: ConfidenceTier::Confirmed,
                summary_key: "compat.cpu.pinned_rejected".to_string(),
                detail: format!(
                    "Pinned CPU model '{pinned_name}' failed compatibility constraints ({unsat})."
                ),
                action: None,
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

    let (chosen_entry, selected_rank) = match selected_candidate {
        Some(candidate) => (candidate.value, Some(candidate.ranked.rank)),
        None => {
            diagnostics.push(CompatDiagnostic {
                code: "COMPAT-CPU-NONE".to_string(),
                severity: DiagnosticSeverity::Blocker,
                confidence: ConfidenceTier::Confirmed,
                summary_key: "compat.cpu.none_available".to_string(),
                detail: "No CPU model survived filtering; falling back to safe baseline."
                    .to_string(),
                action: None,
            });
            let fallback = catalog_for_arch(req.spec.architecture)
                .last()
                .expect("CPU_CATALOG must contain at least one entry per architecture");
            (fallback, None)
        }
    };

    let enable_hyperv = req.spec.qemu_tuning.hyperv_enlightenments
        || (req.spec.qemu_tuning.cpu_model == CpuModelPreset::Auto && guest.wants_hyperv);

    let cpu_plan = compose_cpu_plan(
        chosen_entry,
        contract,
        &kb_effects.stripped_cpu_flags,
        enable_hyperv,
    );

    record_axis_decision(
        trace,
        "cpu",
        Some(chosen_entry.qemu_name.to_string()),
        selected_rank,
        into_runner_ups(survivors),
        rejected,
    );

    cpu_plan
}
