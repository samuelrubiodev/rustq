use rustq_core::Architecture;

use crate::contract::AcceleratorContract;
use crate::guest::{GuestRequirements, SecurityRequirement};
use crate::kb::KbRegistry;
use crate::kb::eval::KbEvalContext;
use crate::kb::schema::{
    ConfidenceTier, FirmwareTrait, KbRule, Predicate, PredicateAtom, RuleEffect,
};
use crate::plan::{
    CompatDiagnostic, CompatRequest, DecisionTrace, DiagnosticSeverity, FirmwarePlan, MachinePlan,
};

pub struct ActiveKbEffects {
    pub forbidden_firmware_traits: Vec<(FirmwareTrait, String, String)>,
    pub cpu_penalties: Vec<(String, i16, String, String)>,
    pub cpu_bonuses: Vec<(String, i16, String, String)>,
    pub stripped_cpu_flags: Vec<String>,
    pub diagnostics: Vec<CompatDiagnostic>,
    pub firmware_degradation_diagnostics: Vec<CompatDiagnostic>,
    pub tpm_emulator_missing_rule: Option<String>,
}

/// Evaluates declarative KB rules conditioned on the resolved accelerator and facts.
pub fn evaluate_kb(
    kb: &KbRegistry,
    req: &CompatRequest<'_>,
    accelerator: rustq_core::AcceleratorKind,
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

/// Cross-axis constraint: derives `MachinePlan` SMM and S3 settings from the chosen firmware.
pub fn machine_plan_for_firmware(base_machine: String, requires_smm: bool) -> MachinePlan {
    MachinePlan {
        name: base_machine,
        smm: requires_smm,
        disable_s3: requires_smm,
    }
}

/// Cross-axis constraint: reports whether the resolved firmware provides Secure Boot.
pub fn firmware_has_secure_boot(plan: &FirmwarePlan) -> bool {
    matches!(
        plan,
        FirmwarePlan::SplitPflash { secure: true, .. }
            | FirmwarePlan::CombinedBios { secure: true, .. }
    )
}

/// Cross-axis constraint: AArch64 Windows 11 assist media requires a USB controller (`qemu-xhci`).
pub fn aarch64_assist_missing_usb(
    arch: Architecture,
    has_win11_assist: bool,
    usb_controller: bool,
) -> bool {
    arch == Architecture::Aarch64 && has_win11_assist && !usb_controller
}
