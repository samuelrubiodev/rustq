use rustq_core::{AssistMediaPolicy, FirmwareMode};

use crate::contract::AcceleratorContract;
use crate::facts::{FirmwareArtifact, FirmwareDeliveryBits};
use crate::guest::{FirmwarePolicy, GuestRequirements, SecurityRequirement};
use crate::kb::schema::{ConfidenceTier, FirmwareTrait};
use crate::plan::{
    CompatActionKind, CompatDiagnostic, CompatRequest, DecisionTrace, DiagnosticSeverity,
    FirmwarePlan, MachinePlan, PolicyMode,
};
use crate::solver::candidates::{
    ScoredCandidate, into_runner_ups, record_axis_decision, sort_survivors_by_rank,
};
use crate::solver::constraints::{ActiveKbEffects, machine_plan_for_firmware};
use crate::solver::rank::{
    CandidateRank, RankedCandidate, RejectedCandidate, RejectionReason, ScoreFactor,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SelectedDelivery {
    SplitPflash,
    CombinedBios,
}

pub struct FirmwareResolution {
    pub plan: FirmwarePlan,
    pub machine: MachinePlan,
    pub secure_boot_degraded: bool,
}

/// Axis 3: resolves UEFI/BIOS firmware and derives machine SMM / S3 flags.
pub fn resolve_firmware(
    req: &CompatRequest<'_>,
    contract: &AcceleratorContract,
    guest: &GuestRequirements,
    kb_effects: &ActiveKbEffects,
    base_machine: String,
    diagnostics: &mut Vec<CompatDiagnostic>,
    trace: &mut DecisionTrace,
) -> FirmwareResolution {
    let use_uefi = match (req.spec.firmware, guest.firmware_policy) {
        (FirmwareMode::Uefi, _) => true,
        (FirmwareMode::Bios, FirmwarePolicy::Required(FirmwareMode::Uefi)) => {
            if req.policy == PolicyMode::Strict {
                diagnostics.push(CompatDiagnostic {
                    code: "COMPAT-FW-UEFI-REQUIRED".to_string(),
                    severity: DiagnosticSeverity::Blocker,
                    confidence: ConfidenceTier::Confirmed,
                    summary_key: "compat.firmware.uefi_required".to_string(),
                    detail:
                        "Guest profile requires UEFI firmware, but BIOS was pinned in strict mode."
                            .to_string(),
                    action: None,
                });
                false
            } else {
                diagnostics.push(CompatDiagnostic {
                    code: "COMPAT-FW-UEFI-UPGRADE".to_string(),
                    severity: DiagnosticSeverity::Adaptation,
                    confidence: ConfidenceTier::Confirmed,
                    summary_key: "compat.firmware.uefi_upgraded".to_string(),
                    detail: "Guest profile requires UEFI firmware; upgrading from legacy BIOS."
                        .to_string(),
                    action: None,
                });
                true
            }
        }
        (FirmwareMode::Bios, _) => false,
    };

    if !use_uefi {
        record_axis_decision(
            trace,
            "firmware",
            Some("legacy-bios".to_string()),
            Some(CandidateRank::new(1, 0, 0, 0)),
            Vec::new(),
            Vec::new(),
        );
        return FirmwareResolution {
            plan: FirmwarePlan::LegacyBios,
            machine: machine_plan_for_firmware(base_machine, false),
            secure_boot_degraded: false,
        };
    }

    let secure_boot_wanted = req.spec.security.secure_boot
        || guest.secure_boot == SecurityRequirement::RequiredOrAssistedBypass;

    let mut survivors: Vec<ScoredCandidate<(&FirmwareArtifact, SelectedDelivery)>> = Vec::new();
    let mut rejected: Vec<RejectedCandidate> = Vec::new();

    let smm_kb_rule = kb_effects
        .forbidden_firmware_traits
        .iter()
        .find(|(t, _, _)| *t == FirmwareTrait::RequiresSmm)
        .map(|(_, id, _)| id.clone());

    for (idx, fw) in req
        .qemu
        .firmwares
        .iter()
        .filter(|fw| fw.arch == req.spec.architecture)
        .enumerate()
    {
        let mut reasons = Vec::new();

        let delivery = if contract.supports_split_pflash
            && fw
                .delivery_modes
                .contains(FirmwareDeliveryBits::SPLIT_PFLASH)
        {
            Some(SelectedDelivery::SplitPflash)
        } else if fw
            .delivery_modes
            .contains(FirmwareDeliveryBits::COMBINED_BIOS)
        {
            Some(SelectedDelivery::CombinedBios)
        } else {
            reasons.push(RejectionReason::NoCompatibleDeliveryMode);
            None
        };

        if fw.requires_smm && !contract.supports_smm {
            reasons.push(RejectionReason::AcceleratorLacksSmm {
                rule_id: smm_kb_rule.clone(),
            });
        }

        for (trait_name, rule_id, reason_key) in &kb_effects.forbidden_firmware_traits {
            let has_trait = match trait_name {
                FirmwareTrait::RequiresSmm => fw.requires_smm,
                FirmwareTrait::SecureBoot => fw.secure_boot,
                FirmwareTrait::EnrolledMsKeys => fw.enrolled_ms_keys,
            };
            if has_trait
                && !(matches!(trait_name, FirmwareTrait::RequiresSmm) && !contract.supports_smm)
            {
                reasons.push(RejectionReason::ForbiddenByKbRule {
                    rule_id: rule_id.clone(),
                    reason_key: reason_key.clone(),
                });
            }
        }

        if reasons.is_empty() {
            let delivery = delivery.expect("delivery must be Some when reasons is empty");
            let fidelity_tier = if secure_boot_wanted {
                if fw.secure_boot { 1 } else { 0 }
            } else if !fw.secure_boot {
                1
            } else {
                0
            };

            let mut perf = 0i16;
            let mut factors = Vec::new();
            if fw.enrolled_ms_keys && secure_boot_wanted {
                perf += 10;
                factors.push(ScoreFactor {
                    source: "firmware_meta".to_string(),
                    delta_stability: 0,
                    delta_performance: 10,
                    reason: "enrolled Microsoft Secure Boot keys".to_string(),
                });
            }
            if delivery == SelectedDelivery::SplitPflash {
                perf += 5;
                factors.push(ScoreFactor {
                    source: "delivery".to_string(),
                    delta_stability: 0,
                    delta_performance: 5,
                    reason: "native split pflash NVRAM persistence".to_string(),
                });
            }
            let tie = -(idx as i16);
            let rank = CandidateRank::new(fidelity_tier, 0, perf, tie);
            survivors.push(ScoredCandidate::new(
                (fw, delivery),
                RankedCandidate {
                    id: fw.id.clone(),
                    rank,
                    factors,
                },
            ));
        } else {
            rejected.push(RejectedCandidate {
                id: fw.id.clone(),
                reasons,
            });
        }
    }

    sort_survivors_by_rank(&mut survivors);

    if survivors.is_empty() {
        if secure_boot_wanted {
            diagnostics.extend(kb_effects.firmware_degradation_diagnostics.iter().cloned());
        }
        let uefi_mandatory = guest.firmware_policy == FirmwarePolicy::Required(FirmwareMode::Uefi)
            || req.policy == PolicyMode::Strict;
        if uefi_mandatory {
            diagnostics.push(CompatDiagnostic {
                code: "COMPAT-FW-NONE".to_string(),
                severity: DiagnosticSeverity::Blocker,
                confidence: ConfidenceTier::Confirmed,
                summary_key: "compat.firmware.none_found".to_string(),
                detail: format!(
                    "Guest {:?} requires UEFI firmware, but no compatible UEFI firmware artifact is available for this QEMU installation / accelerator.",
                    guest.profile
                ),
                action: Some(CompatActionKind::FallbackStandardUefi),
            });
            record_axis_decision(trace, "firmware", None, None, Vec::new(), rejected);
        } else {
            diagnostics.push(CompatDiagnostic {
                code: "COMPAT-FW-NONE".to_string(),
                severity: DiagnosticSeverity::Adaptation,
                confidence: ConfidenceTier::Confirmed,
                summary_key: "compat.firmware.none_found".to_string(),
                detail: "No compatible UEFI firmware artifact found; falling back to legacy BIOS."
                    .to_string(),
                action: Some(CompatActionKind::FallbackStandardUefi),
            });
            record_axis_decision(
                trace,
                "firmware",
                Some("legacy-bios".to_string()),
                None,
                Vec::new(),
                rejected,
            );
        }
        return FirmwareResolution {
            plan: FirmwarePlan::LegacyBios,
            machine: machine_plan_for_firmware(base_machine, false),
            secure_boot_degraded: secure_boot_wanted,
        };
    }

    let chosen = survivors.remove(0);
    let (chosen_fw, chosen_delivery) = chosen.value;
    let smm = chosen_fw.requires_smm;
    let secure_boot_degraded = secure_boot_wanted && !chosen_fw.secure_boot;

    if secure_boot_degraded {
        diagnostics.extend(kb_effects.firmware_degradation_diagnostics.iter().cloned());
        let unsat_summary = rejected
            .iter()
            .map(|r| format!("{}: {:?}", r.id, r.reasons))
            .collect::<Vec<_>>()
            .join("; ");
        let assisted_bypass_configured = !req.spec.security.secure_boot
            && guest.secure_boot == SecurityRequirement::RequiredOrAssistedBypass
            && req.spec.security.win11_assist != AssistMediaPolicy::Disable;
        diagnostics.push(CompatDiagnostic {
            code: "COMPAT-SECBOOT-DEGRADED".to_string(),
            severity: match req.policy {
                PolicyMode::Automatic => DiagnosticSeverity::Adaptation,
                PolicyMode::Strict if assisted_bypass_configured => DiagnosticSeverity::Adaptation,
                PolicyMode::Strict => DiagnosticSeverity::Blocker,
            },
            confidence: ConfidenceTier::Confirmed,
            summary_key: "compat.firmware.secboot_degraded".to_string(),
            detail: format!(
                "Secure Boot firmware unavailable on this backend ({unsat_summary}); using '{}'.",
                chosen_fw.id
            ),
            action: Some(CompatActionKind::FallbackStandardUefi),
        });
    }

    let plan = match chosen_delivery {
        SelectedDelivery::SplitPflash => FirmwarePlan::SplitPflash {
            firmware_id: chosen_fw.id.clone(),
            code_path: chosen_fw.code_path.clone(),
            vars_template_path: chosen_fw.vars_template_path.clone(),
            secure: chosen_fw.secure_boot,
        },
        SelectedDelivery::CombinedBios => FirmwarePlan::CombinedBios {
            firmware_id: chosen_fw.id.clone(),
            code_path: chosen_fw.code_path.clone(),
            vars_template_path: chosen_fw.vars_template_path.clone(),
            secure: chosen_fw.secure_boot,
        },
    };

    record_axis_decision(
        trace,
        "firmware",
        Some(chosen_fw.id.clone()),
        Some(chosen.ranked.rank),
        into_runner_ups(survivors),
        rejected,
    );

    FirmwareResolution {
        plan,
        machine: machine_plan_for_firmware(base_machine, smm),
        secure_boot_degraded,
    }
}
