use rustq_core::{
    AcceleratorKind, Architecture, AssistMediaPolicy, CpuModelPreset, FirmwareMode, GuestOsProfile,
    NetworkMode, NicModel, TpmModel, WhpxIrqchipMode,
};

use crate::contract::AcceleratorContract;
use crate::facts::{
    AcceleratorAvailability, DetectedIsoOs, DeviceBits, DisplayBits, FirmwareArtifact,
    FirmwareDeliveryBits, HostOsInfo, IsoFacts, IsoInspectionConfidence, ProbeCompleteness,
    TpmBackendBits,
};
use crate::guest::{FirmwarePolicy, GuestRequirements, SecurityRequirement};
use crate::kb::KbRegistry;
use crate::kb::eval::KbEvalContext;
use crate::kb::schema::{
    ConfidenceTier, FirmwareTrait, KbRule, Predicate, PredicateAtom, RuleEffect,
};
use crate::plan::{
    AuxMediaPlan, AxisDecision, CompatActionKind, CompatDiagnostic, CompatRequest, CpuPlan,
    DecisionTrace, DevicePlan, DiagnosticSeverity, DisplayBackend, FirmwarePlan, MachinePlan,
    PolicyMode, TpmPlan,
};
use crate::solver::cpu_algebra::compose_cpu_plan;
use crate::solver::cpu_catalog::{CPU_CATALOG, CpuCatalogEntry, catalog_for_arch};
use crate::solver::rank::{
    CandidateRank, RankedCandidate, RejectedCandidate, RejectionReason, ScoreFactor,
};

const ACCELERATOR_DOMAIN: [AcceleratorKind; 4] = [
    AcceleratorKind::Kvm,
    AcceleratorKind::Whpx,
    AcceleratorKind::Hvf,
    AcceleratorKind::Tcg,
];

pub struct ActiveKbEffects {
    pub forbidden_firmware_traits: Vec<(FirmwareTrait, String, String)>,
    pub cpu_penalties: Vec<(String, i16, String, String)>,
    pub cpu_bonuses: Vec<(String, i16, String, String)>,
    pub stripped_cpu_flags: Vec<String>,
    pub diagnostics: Vec<CompatDiagnostic>,
    pub firmware_degradation_diagnostics: Vec<CompatDiagnostic>,
    pub tpm_emulator_missing_rule: Option<String>,
}

pub fn resolve_accelerator(
    req: &CompatRequest<'_>,
    diagnostics: &mut Vec<CompatDiagnostic>,
    trace: &mut DecisionTrace,
) -> (AcceleratorKind, bool) {
    let mut survivors: Vec<(AcceleratorKind, RankedCandidate)> = Vec::new();
    let mut rejected: Vec<RejectedCandidate> = Vec::new();

    for (idx, kind) in ACCELERATOR_DOMAIN.iter().copied().enumerate() {
        let contract = AcceleratorContract::for_kind(kind);
        let mut reasons = Vec::new();

        if req.qemu.completeness != ProbeCompleteness::FallbackOnly
            && !req.qemu.accelerators.supports(kind)
        {
            reasons.push(RejectionReason::AcceleratorUnsupportedByQemu);
        }

        let host_probe = req.host.accelerators.iter().find(|p| p.kind == kind);
        match host_probe {
            Some(probe) if probe.availability == AcceleratorAvailability::Available => {}
            Some(probe) => {
                let reason = match &probe.availability {
                    AcceleratorAvailability::Unavailable { reason }
                    | AcceleratorAvailability::PermissionDenied { reason } => reason.clone(),
                    AcceleratorAvailability::Available => String::new(),
                };
                reasons.push(RejectionReason::AcceleratorUnavailableOnHost { reason });
            }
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
            let rank = CandidateRank::new(1, 0, contract.performance_score, tie);
            survivors.push((
                kind,
                RankedCandidate {
                    id: accel_label(kind).to_string(),
                    rank,
                    factors: vec![ScoreFactor {
                        source: "contract".to_string(),
                        delta_stability: 0,
                        delta_performance: contract.performance_score,
                        reason: "accelerator contract performance baseline".to_string(),
                    }],
                },
            ));
        } else {
            rejected.push(RejectedCandidate {
                id: accel_label(kind).to_string(),
                reasons,
            });
        }
    }

    survivors.sort_by_key(|a| std::cmp::Reverse(a.1.rank));

    let pinned = if req.spec.accelerator == AcceleratorKind::Auto {
        None
    } else {
        Some(req.spec.accelerator)
    };

    let selected_pair = if let Some(pinned_kind) = pinned {
        if let Some(pos) = survivors.iter().position(|(k, _)| *k == pinned_kind) {
            let chosen = survivors.remove(pos);
            Some(chosen)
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

    let (selected_kind, selected_rank) = match selected_pair {
        Some((kind, ranked)) => (kind, Some(ranked.rank)),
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

    trace.axes.push(AxisDecision {
        axis: "accelerator".to_string(),
        selected: Some(accel_label(selected_kind).to_string()),
        selected_rank,
        runner_ups: survivors.into_iter().map(|(_, r)| r).collect(),
        rejected,
    });

    let whpx_irqchip_off = selected_kind == AcceleratorKind::Whpx
        && req.spec.qemu_tuning.whpx_irqchip == WhpxIrqchipMode::Off;

    (selected_kind, whpx_irqchip_off)
}

pub fn evaluate_kb(
    kb: &KbRegistry,
    req: &CompatRequest<'_>,
    accelerator: AcceleratorKind,
    contract: &AcceleratorContract,
    guest: &GuestRequirements,
    trace: &mut DecisionTrace,
) -> ActiveKbEffects {
    let secure_boot_requested = req.spec.security.secure_boot
        || guest.secure_boot == SecurityRequirement::RequiredOrAssistedBypass;
    let tpm_requested = req.spec.security.tpm_enabled
        || guest.tpm2 == SecurityRequirement::RequiredOrAssistedBypass;

    let ctx = KbEvalContext {
        host: req.host,
        qemu: req.qemu,
        accelerator,
        contract,
        guest_arch: req.spec.architecture,
        guest_os: req.spec.guest_os,
        secure_boot_requested,
        tpm_requested,
    };

    let matched = kb.matched_rules(&ctx);
    let mut effects = ActiveKbEffects {
        forbidden_firmware_traits: Vec::new(),
        cpu_penalties: Vec::new(),
        cpu_bonuses: Vec::new(),
        stripped_cpu_flags: Vec::new(),
        diagnostics: Vec::new(),
        firmware_degradation_diagnostics: Vec::new(),
        tpm_emulator_missing_rule: None,
    };

    for rule in matched {
        trace.matched_rules.push(rule.id.clone());
        apply_rule_effects(rule, &mut effects, trace);
    }

    effects
}

fn predicate_mentions_tpm_emulator_missing(p: &Predicate) -> bool {
    match p {
        Predicate::All { all } => all.iter().any(predicate_mentions_tpm_emulator_missing),
        Predicate::Any { any } => any.iter().any(predicate_mentions_tpm_emulator_missing),
        Predicate::Not { not } => predicate_mentions_tpm_emulator_missing(not),
        Predicate::Atom(PredicateAtom::QemuSupportsTpmEmulator(false)) => true,
        Predicate::Atom(_) => false,
    }
}

fn apply_rule_effects(rule: &KbRule, out: &mut ActiveKbEffects, trace: &mut DecisionTrace) {
    let defers_to_firmware_degradation = rule
        .effects
        .iter()
        .any(|e| matches!(e, RuleEffect::ForbidFirmwareTrait { .. }));

    match rule.confidence {
        ConfidenceTier::Hypothesis => {
            trace.notes.push(format!(
                "Hypothesis rule '{}' matched (informational only; no rank or filter changes): {}",
                rule.id, rule.description
            ));
        }
        ConfidenceTier::Reproduced => {
            for effect in &rule.effects {
                match effect {
                    RuleEffect::ForbidFirmwareTrait { .. } | RuleEffect::StripCpuFlags { .. } => {
                        // Reproduced rules never hard-forbid or mutate CPU flags.
                    }
                    RuleEffect::PenalizeCpuModels {
                        models,
                        penalty,
                        reason_key,
                    } => {
                        let attenuated = (*penalty / 2).max(1);
                        for model in models {
                            out.cpu_penalties.push((
                                model.clone(),
                                attenuated,
                                rule.id.clone(),
                                reason_key.clone(),
                            ));
                        }
                    }
                    RuleEffect::BonusCpuModel {
                        model,
                        bonus,
                        reason_key,
                    } => {
                        let attenuated = (*bonus / 2).max(1);
                        out.cpu_bonuses.push((
                            model.clone(),
                            attenuated,
                            rule.id.clone(),
                            reason_key.clone(),
                        ));
                    }
                    RuleEffect::EmitDiagnostic {
                        summary_key,
                        action,
                        ..
                    } => {
                        out.diagnostics.push(CompatDiagnostic {
                            code: rule.id.clone(),
                            severity: DiagnosticSeverity::Warning,
                            confidence: ConfidenceTier::Reproduced,
                            summary_key: summary_key.clone(),
                            detail: rule.description.clone(),
                            action: *action,
                        });
                    }
                }
            }
        }
        ConfidenceTier::Confirmed => {
            if rule
                .when
                .as_ref()
                .is_some_and(predicate_mentions_tpm_emulator_missing)
                && out.tpm_emulator_missing_rule.is_none()
            {
                out.tpm_emulator_missing_rule = Some(rule.id.clone());
            }
            for effect in &rule.effects {
                match effect {
                    RuleEffect::ForbidFirmwareTrait {
                        trait_name,
                        reason_key,
                    } => {
                        out.forbidden_firmware_traits.push((
                            *trait_name,
                            rule.id.clone(),
                            reason_key.clone(),
                        ));
                    }
                    RuleEffect::PenalizeCpuModels {
                        models,
                        penalty,
                        reason_key,
                    } => {
                        for model in models {
                            out.cpu_penalties.push((
                                model.clone(),
                                *penalty,
                                rule.id.clone(),
                                reason_key.clone(),
                            ));
                        }
                    }
                    RuleEffect::BonusCpuModel {
                        model,
                        bonus,
                        reason_key,
                    } => {
                        out.cpu_bonuses.push((
                            model.clone(),
                            *bonus,
                            rule.id.clone(),
                            reason_key.clone(),
                        ));
                    }
                    RuleEffect::StripCpuFlags { flags, .. } => {
                        out.stripped_cpu_flags.extend(flags.iter().cloned());
                    }
                    RuleEffect::EmitDiagnostic {
                        severity,
                        summary_key,
                        action,
                    } => {
                        let diag = CompatDiagnostic {
                            code: rule.id.clone(),
                            severity: *severity,
                            confidence: ConfidenceTier::Confirmed,
                            summary_key: summary_key.clone(),
                            detail: rule.description.clone(),
                            action: *action,
                        };
                        if defers_to_firmware_degradation {
                            out.firmware_degradation_diagnostics.push(diag);
                        } else {
                            out.diagnostics.push(diag);
                        }
                    }
                }
            }
        }
    }
}

pub fn resolve_machine(req: &CompatRequest<'_>, trace: &mut DecisionTrace) -> String {
    let domain: &[(&str, i16, i16)] = match req.spec.architecture {
        Architecture::X86_64 => &[("q35", 100, 2), ("pc", 40, 1)],
        Architecture::Aarch64 => &[("virt", 100, 2)],
    };

    let mut survivors: Vec<(String, RankedCandidate)> = Vec::new();
    let mut rejected: Vec<RejectedCandidate> = Vec::new();

    for &(name, perf, tie) in domain {
        let mut reasons = Vec::new();
        if req.qemu.completeness == ProbeCompleteness::Complete
            && !req.qemu.machines.is_empty()
            && !req.qemu.machines.contains(name)
        {
            reasons.push(RejectionReason::MachineUnsupportedByQemu);
        }

        if reasons.is_empty() {
            let rank = CandidateRank::new(1, 0, perf, tie);
            survivors.push((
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

    survivors.sort_by_key(|a| std::cmp::Reverse(a.1.rank));

    let (selected, selected_rank) = if survivors.is_empty() {
        (domain[0].0.to_string(), None)
    } else {
        let chosen = survivors.remove(0);
        (chosen.0, Some(chosen.1.rank))
    };

    trace.axes.push(AxisDecision {
        axis: "machine".to_string(),
        selected: Some(selected.clone()),
        selected_rank,
        runner_ups: survivors.into_iter().map(|(_, r)| r).collect(),
        rejected,
    });

    selected
}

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
        trace.axes.push(AxisDecision {
            axis: "firmware".to_string(),
            selected: Some("legacy-bios".to_string()),
            selected_rank: Some(CandidateRank::new(1, 0, 0, 0)),
            runner_ups: Vec::new(),
            rejected: Vec::new(),
        });
        return FirmwareResolution {
            plan: FirmwarePlan::LegacyBios,
            machine: MachinePlan {
                name: base_machine,
                smm: false,
                disable_s3: false,
            },
            secure_boot_degraded: false,
        };
    }

    let secure_boot_wanted = req.spec.security.secure_boot
        || guest.secure_boot == SecurityRequirement::RequiredOrAssistedBypass;

    let mut survivors: Vec<(&FirmwareArtifact, SelectedDelivery, RankedCandidate)> = Vec::new();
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
            survivors.push((
                fw,
                delivery,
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

    survivors.sort_by_key(|a| std::cmp::Reverse(a.2.rank));

    if survivors.is_empty() {
        if secure_boot_wanted {
            diagnostics.extend(kb_effects.firmware_degradation_diagnostics.iter().cloned());
        }
        diagnostics.push(CompatDiagnostic {
            code: "COMPAT-FW-NONE".to_string(),
            severity: match req.policy {
                PolicyMode::Automatic => DiagnosticSeverity::Warning,
                PolicyMode::Strict => DiagnosticSeverity::Blocker,
            },
            confidence: ConfidenceTier::Confirmed,
            summary_key: "compat.firmware.none_found".to_string(),
            detail: "No compatible UEFI firmware artifact found; falling back to legacy BIOS."
                .to_string(),
            action: Some(CompatActionKind::FallbackStandardUefi),
        });
        trace.axes.push(AxisDecision {
            axis: "firmware".to_string(),
            selected: Some("legacy-bios".to_string()),
            selected_rank: None,
            runner_ups: Vec::new(),
            rejected,
        });
        return FirmwareResolution {
            plan: FirmwarePlan::LegacyBios,
            machine: MachinePlan {
                name: base_machine,
                smm: false,
                disable_s3: false,
            },
            secure_boot_degraded: secure_boot_wanted,
        };
    }

    let (chosen_fw, chosen_delivery, chosen_rank) = survivors.remove(0);
    let smm = chosen_fw.requires_smm;
    let secure_boot_degraded = secure_boot_wanted && !chosen_fw.secure_boot;

    if secure_boot_degraded {
        diagnostics.extend(kb_effects.firmware_degradation_diagnostics.iter().cloned());
        let unsat_summary = rejected
            .iter()
            .map(|r| format!("{}: {:?}", r.id, r.reasons))
            .collect::<Vec<_>>()
            .join("; ");
        diagnostics.push(CompatDiagnostic {
            code: "COMPAT-SECBOOT-DEGRADED".to_string(),
            severity: match req.policy {
                PolicyMode::Automatic => DiagnosticSeverity::Adaptation,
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

    trace.axes.push(AxisDecision {
        axis: "firmware".to_string(),
        selected: Some(chosen_fw.id.clone()),
        selected_rank: Some(chosen_rank.rank),
        runner_ups: survivors.into_iter().map(|(_, _, r)| r).collect(),
        rejected,
    });

    FirmwareResolution {
        plan,
        machine: MachinePlan {
            name: base_machine,
            smm,
            disable_s3: smm,
        },
        secure_boot_degraded,
    }
}

pub fn resolve_security_and_assist(
    req: &CompatRequest<'_>,
    guest: &GuestRequirements,
    kb_effects: &ActiveKbEffects,
    secure_boot_degraded: bool,
    firmware_has_secure_boot: bool,
    diagnostics: &mut Vec<CompatDiagnostic>,
    trace: &mut DecisionTrace,
) -> (TpmPlan, Vec<AuxMediaPlan>) {
    let tpm_wanted = req.spec.security.tpm_enabled
        || guest.tpm2 == SecurityRequirement::RequiredOrAssistedBypass;

    let (preferred_tpm_device, preferred_tpm_bit) = match req.spec.architecture {
        Architecture::X86_64 => {
            let (primary, fallback) = match req.spec.security.tpm_model {
                TpmModel::Crb => (
                    ("tpm-crb", DeviceBits::TPM_CRB),
                    ("tpm-tis", DeviceBits::TPM_TIS),
                ),
                TpmModel::Tis => (
                    ("tpm-tis", DeviceBits::TPM_TIS),
                    ("tpm-crb", DeviceBits::TPM_CRB),
                ),
            };
            if req.qemu.devices.contains(primary.1) {
                primary
            } else if req.qemu.devices.contains(fallback.1) {
                fallback
            } else {
                primary
            }
        }
        Architecture::Aarch64 => ("tpm-tis-device", DeviceBits::TPM_TIS_DEVICE),
    };

    let mut survivors: Vec<(String, RankedCandidate)> = Vec::new();
    let mut rejected: Vec<RejectedCandidate> = Vec::new();

    if tpm_wanted {
        let mut native_reasons = Vec::new();
        if !req.qemu.tpm_backends.contains(TpmBackendBits::EMULATOR) {
            native_reasons.push(RejectionReason::QemuMissingTpmEmulator {
                rule_id: kb_effects.tpm_emulator_missing_rule.clone(),
            });
        }
        if !req.qemu.devices.contains(preferred_tpm_bit) {
            native_reasons.push(RejectionReason::QemuMissingTpmDevice {
                device: preferred_tpm_device.to_string(),
            });
        }
        if req.qemu.swtpm.is_none() {
            native_reasons.push(RejectionReason::SwtpmBinaryMissing);
        }

        if native_reasons.is_empty() {
            survivors.push((
                "native_tpm2".to_string(),
                RankedCandidate {
                    id: "native_tpm2".to_string(),
                    rank: CandidateRank::new(1, 0, 100, 3),
                    factors: vec![ScoreFactor {
                        source: "tpm_probe".to_string(),
                        delta_stability: 0,
                        delta_performance: 100,
                        reason: format!("native swtpm emulator with {preferred_tpm_device}"),
                    }],
                },
            ));
        } else {
            rejected.push(RejectedCandidate {
                id: "native_tpm2".to_string(),
                reasons: native_reasons,
            });
        }

        if guest.tpm2 == SecurityRequirement::RequiredOrAssistedBypass {
            survivors.push((
                "assisted_bypass".to_string(),
                RankedCandidate {
                    id: "assisted_bypass".to_string(),
                    rank: CandidateRank::new(0, 0, 50, 2),
                    factors: vec![ScoreFactor {
                        source: "guest_requirements".to_string(),
                        delta_stability: 0,
                        delta_performance: 50,
                        reason: "assisted unattended bypass when native TPM 2.0 is unavailable"
                            .to_string(),
                    }],
                },
            ));
        }
    }

    survivors.push((
        "disabled".to_string(),
        RankedCandidate {
            id: "disabled".to_string(),
            rank: CandidateRank::new(if tpm_wanted { 0 } else { 1 }, 0, 0, 1),
            factors: Vec::new(),
        },
    ));

    survivors.sort_by_key(|a| std::cmp::Reverse(a.1.rank));
    let (chosen_id, chosen_rank) = survivors.remove(0);

    let (tpm_plan, tpm_degraded) = match chosen_id.as_str() {
        "native_tpm2" => {
            let swtpm_binary = req
                .qemu
                .swtpm
                .as_ref()
                .expect("swtpm must be Some when native_tpm2 survived")
                .binary_path
                .clone();
            (
                TpmPlan::SwtpmEmulator {
                    device: preferred_tpm_device.to_string(),
                    swtpm_binary,
                },
                false,
            )
        }
        _ => (TpmPlan::Disabled, tpm_wanted),
    };

    if tpm_degraded {
        let unsat = rejected
            .iter()
            .find(|r| r.id == "native_tpm2")
            .map(|r| format!("{:?}", r.reasons))
            .unwrap_or_else(|| "unavailable".to_string());
        diagnostics.push(CompatDiagnostic {
            code: "COMPAT-TPM-DEGRADED".to_string(),
            severity: match req.policy {
                PolicyMode::Automatic => DiagnosticSeverity::Adaptation,
                PolicyMode::Strict => DiagnosticSeverity::Blocker,
            },
            confidence: ConfidenceTier::Confirmed,
            summary_key: "compat.tpm.degraded".to_string(),
            detail: if chosen_id == "assisted_bypass" {
                format!(
                    "Native TPM 2.0 unavailable ({unsat}); planning assisted unattended bypass media instead."
                )
            } else {
                format!("Native TPM 2.0 unavailable ({unsat}); TPM disabled.")
            },
            action: if guest.tpm2 == SecurityRequirement::RequiredOrAssistedBypass {
                Some(CompatActionKind::AttachWin11Assist)
            } else {
                None
            },
        });
    }

    let mut auxiliary_media = Vec::new();
    let bypass_ram = req.spec.memory_mib < 4096;

    match req.spec.security.win11_assist {
        AssistMediaPolicy::Disable => {
            trace.notes.push(
                "Win11 assist ISO suppressed by user policy (AssistMediaPolicy::Disable)."
                    .to_string(),
            );
        }
        AssistMediaPolicy::ForceEnable => {
            let bypass_tpm = tpm_degraded || !matches!(tpm_plan, TpmPlan::SwtpmEmulator { .. });
            let bypass_secboot = secure_boot_degraded || !firmware_has_secure_boot;
            auxiliary_media.push(AuxMediaPlan::Win11UnattendIso {
                bypass_tpm,
                bypass_secboot,
                bypass_ram,
                bypass_cpu: true,
            });
            trace.notes.push(
                "Win11 assist ISO forced by user policy (AssistMediaPolicy::ForceEnable)."
                    .to_string(),
            );
            diagnostics.push(CompatDiagnostic {
                code: "COMPAT-WIN11-ASSIST-FORCED".to_string(),
                severity: DiagnosticSeverity::Info,
                confidence: ConfidenceTier::Confirmed,
                summary_key: "compat.win11_assist.forced".to_string(),
                detail: "Windows 11 unattended assist ISO forced by user policy.".to_string(),
                action: None,
            });
        }
        AssistMediaPolicy::Auto => {
            let is_win11_by_profile = guest.tpm2 == SecurityRequirement::RequiredOrAssistedBypass;
            let is_win11_by_iso = req.iso_facts.is_some_and(IsoFacts::is_windows11);
            let verified_non_windows = req.iso_facts.is_some_and(|iso| {
                iso.confidence == IsoInspectionConfidence::Verified
                    && matches!(iso.detected_os, DetectedIsoOs::Linux | DetectedIsoOs::Bsd)
            });

            if verified_non_windows {
                if req.spec.guest_os == GuestOsProfile::Windows11 {
                    diagnostics.push(CompatDiagnostic {
                        code: "COMPAT-ISO-PROFILE-MISMATCH".to_string(),
                        severity: DiagnosticSeverity::Warning,
                        confidence: ConfidenceTier::Confirmed,
                        summary_key: "compat.iso.profile_mismatch".to_string(),
                        detail: "Guest profile is Windows 11, but the verified installation ISO is not Windows; suppressing Windows 11 assist ISO."
                            .to_string(),
                        action: None,
                    });
                }
            } else if is_win11_by_iso && req.spec.guest_os != GuestOsProfile::Windows11 {
                let confidence = match req.iso_facts.map(|f| f.confidence) {
                    Some(IsoInspectionConfidence::Verified) => ConfidenceTier::Confirmed,
                    _ => ConfidenceTier::Reproduced,
                };
                diagnostics.push(CompatDiagnostic {
                    code: "COMPAT-ISO-WIN11-DETECTED".to_string(),
                    severity: DiagnosticSeverity::Info,
                    confidence,
                    summary_key: "compat.iso.win11_detected".to_string(),
                    detail: "Detected a Windows 11 installation ISO despite non-Windows11 guest profile."
                        .to_string(),
                    action: None,
                });

                let bypass_tpm = tpm_degraded || !matches!(tpm_plan, TpmPlan::SwtpmEmulator { .. });
                let bypass_secboot = secure_boot_degraded || !firmware_has_secure_boot;
                if bypass_tpm || bypass_secboot {
                    auxiliary_media.push(AuxMediaPlan::Win11UnattendIso {
                        bypass_tpm,
                        bypass_secboot,
                        bypass_ram,
                        bypass_cpu: true,
                    });
                }
            } else if is_win11_by_profile {
                let bypass_tpm =
                    tpm_degraded && guest.tpm2 == SecurityRequirement::RequiredOrAssistedBypass;
                let bypass_secboot = secure_boot_degraded
                    && guest.secure_boot == SecurityRequirement::RequiredOrAssistedBypass;
                if bypass_tpm || bypass_secboot {
                    auxiliary_media.push(AuxMediaPlan::Win11UnattendIso {
                        bypass_tpm,
                        bypass_secboot,
                        bypass_ram,
                        bypass_cpu: true,
                    });
                }
            }
        }
    }

    trace.axes.push(AxisDecision {
        axis: "tpm".to_string(),
        selected: Some(chosen_id),
        selected_rank: Some(chosen_rank.rank),
        runner_ups: survivors.into_iter().map(|(_, r)| r).collect(),
        rejected,
    });

    (tpm_plan, auxiliary_media)
}

pub fn resolve_cpu(
    req: &CompatRequest<'_>,
    contract: &AcceleratorContract,
    guest: &GuestRequirements,
    kb_effects: &ActiveKbEffects,
    diagnostics: &mut Vec<CompatDiagnostic>,
    trace: &mut DecisionTrace,
) -> CpuPlan {
    let mut survivors: Vec<(&'static CpuCatalogEntry, RankedCandidate)> = Vec::new();
    let mut rejected: Vec<RejectedCandidate> = Vec::new();

    for entry in catalog_for_arch(req.spec.architecture) {
        let mut reasons = Vec::new();

        if req.qemu.completeness == ProbeCompleteness::Complete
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
            survivors.push((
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

    survivors.sort_by_key(|a| std::cmp::Reverse(a.1.rank));

    let pinned_preset = if req.spec.qemu_tuning.cpu_model == CpuModelPreset::Auto {
        None
    } else {
        Some(req.spec.qemu_tuning.cpu_model)
    };

    let selected_pair = if let Some(preset) = pinned_preset {
        if let Some(pos) = survivors
            .iter()
            .position(|(entry, _)| entry.preset == Some(preset))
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

    let (chosen_entry, selected_rank) = match selected_pair {
        Some((entry, ranked)) => (entry, Some(ranked.rank)),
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

    trace.axes.push(AxisDecision {
        axis: "cpu".to_string(),
        selected: Some(chosen_entry.qemu_name.to_string()),
        selected_rank,
        runner_ups: survivors.into_iter().map(|(_, r)| r).collect(),
        rejected,
    });

    cpu_plan
}

pub fn resolve_devices(
    req: &CompatRequest<'_>,
    guest: &GuestRequirements,
    diagnostics: &mut Vec<CompatDiagnostic>,
    trace: &mut DecisionTrace,
) -> DevicePlan {
    let (gpu_device, gpu_bit) = match req.spec.architecture {
        Architecture::X86_64 => ("virtio-vga".to_string(), DeviceBits::VIRTIO_VGA),
        Architecture::Aarch64 => ("virtio-gpu-pci".to_string(), DeviceBits::VIRTIO_GPU_PCI),
    };

    if req.qemu.completeness == ProbeCompleteness::Complete && req.qemu.devices != DeviceBits::EMPTY
    {
        if !req.qemu.devices.contains(gpu_bit) {
            diagnostics.push(CompatDiagnostic {
                code: "COMPAT-DEV-GPU-MISSING".to_string(),
                severity: DiagnosticSeverity::Warning,
                confidence: ConfidenceTier::Confirmed,
                summary_key: "compat.devices.gpu_missing".to_string(),
                detail: format!(
                    "Expected GPU device '{gpu_device}' was not reported by QEMU -device help."
                ),
                action: None,
            });
        }
        if req.spec.network.mode == NetworkMode::UserNat {
            let nic_bit = match req.spec.network.model {
                NicModel::VirtioNet => DeviceBits::VIRTIO_NET_PCI,
                NicModel::E1000 => DeviceBits::E1000,
                NicModel::Rtl8139 => DeviceBits::RTL8139,
            };
            if !req.qemu.devices.contains(nic_bit) {
                diagnostics.push(CompatDiagnostic {
                    code: "COMPAT-DEV-NIC-MISSING".to_string(),
                    severity: DiagnosticSeverity::Warning,
                    confidence: ConfidenceTier::Confirmed,
                    summary_key: "compat.devices.nic_missing".to_string(),
                    detail: format!(
                        "Requested NIC device '{}' was not reported by QEMU -device help.",
                        req.spec.network.model.qemu_device()
                    ),
                    action: None,
                });
            }
        }
    }

    let display_candidates = [
        (DisplayBackend::Cocoa, DisplayBits::COCOA),
        (DisplayBackend::Gtk, DisplayBits::GTK),
        (DisplayBackend::Sdl, DisplayBits::SDL),
        (DisplayBackend::None, DisplayBits::NONE),
    ];

    let fallback_display = if matches!(req.host.os, HostOsInfo::MacOs { .. }) {
        DisplayBackend::Cocoa
    } else {
        DisplayBackend::Gtk
    };

    let display_backend = display_candidates
        .iter()
        .find(|(_, bit)| req.qemu.displays.contains(*bit))
        .map(|(backend, _)| *backend)
        .unwrap_or(fallback_display);

    let zoom_to_fit = display_backend == DisplayBackend::Gtk;

    trace.axes.push(AxisDecision {
        axis: "devices".to_string(),
        selected: Some(format!(
            "gpu={gpu_device}, display={}",
            display_backend.qemu_arg(zoom_to_fit)
        )),
        selected_rank: Some(CandidateRank::new(1, 0, 100, 1)),
        runner_ups: Vec::new(),
        rejected: Vec::new(),
    });

    DevicePlan {
        gpu_device,
        display_backend,
        zoom_to_fit,
        guest_resolution: req.spec.guest_resolution,
        network: req.spec.network.clone(),
        rtc_base: guest.rtc_base,
    }
}

fn accel_label(kind: AcceleratorKind) -> &'static str {
    match kind {
        AcceleratorKind::Kvm => "kvm",
        AcceleratorKind::Whpx => "whpx",
        AcceleratorKind::Hvf => "hvf",
        AcceleratorKind::Tcg => "tcg",
        AcceleratorKind::Auto => "auto",
    }
}
