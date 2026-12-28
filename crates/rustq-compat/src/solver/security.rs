use rustq_core::{Architecture, AssistMediaPolicy, GuestOsProfile, TpmModel};

use crate::facts::{DetectedIsoOs, DeviceBits, IsoFacts, IsoInspectionConfidence, TpmBackendBits};
use crate::guest::{GuestRequirements, SecurityRequirement};
use crate::kb::schema::ConfidenceTier;
use crate::plan::{
    AuxMediaPlan, CompatActionKind, CompatDiagnostic, CompatRequest, DecisionTrace,
    DiagnosticSeverity, PolicyMode, TpmPlan,
};
use crate::solver::candidates::{
    ScoredCandidate, into_runner_ups, record_axis_decision, sort_survivors_by_rank,
};
use crate::solver::constraints::ActiveKbEffects;
use crate::solver::rank::{
    CandidateRank, RankedCandidate, RejectedCandidate, RejectionReason, ScoreFactor,
};

/// Axis 4: resolves TPM 2.0 emulation and auxiliary unattended assist media.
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

    let mut survivors: Vec<ScoredCandidate<String>> = Vec::new();
    let mut rejected: Vec<RejectedCandidate> = Vec::new();

    let tpmdev_probed = req.qemu.probe_succeeded("-tpmdev help");
    let devices_probed =
        req.qemu.probe_succeeded("-device help") && req.qemu.devices != DeviceBits::EMPTY;

    if tpm_wanted {
        let mut native_reasons = Vec::new();
        if tpmdev_probed && !req.qemu.tpm_backends.contains(TpmBackendBits::EMULATOR) {
            native_reasons.push(RejectionReason::QemuMissingTpmEmulator {
                rule_id: kb_effects.tpm_emulator_missing_rule.clone(),
            });
        }
        if devices_probed && !req.qemu.devices.contains(preferred_tpm_bit) {
            native_reasons.push(RejectionReason::QemuMissingTpmDevice {
                device: preferred_tpm_device.to_string(),
            });
        }
        if req.qemu.swtpm.is_none() {
            native_reasons.push(RejectionReason::SwtpmBinaryMissing);
        }

        if native_reasons.is_empty() {
            survivors.push(ScoredCandidate::new(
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
            survivors.push(ScoredCandidate::new(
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

    survivors.push(ScoredCandidate::new(
        "disabled".to_string(),
        RankedCandidate {
            id: "disabled".to_string(),
            rank: CandidateRank::new(if tpm_wanted { 0 } else { 1 }, 0, 0, 1),
            factors: Vec::new(),
        },
    ));

    sort_survivors_by_rank(&mut survivors);
    let chosen = survivors.remove(0);
    let chosen_id = chosen.value;
    let chosen_rank = chosen.ranked;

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
        let assisted_bypass_configured = !req.spec.security.tpm_enabled
            && guest.tpm2 == SecurityRequirement::RequiredOrAssistedBypass
            && req.spec.security.win11_assist != AssistMediaPolicy::Disable;
        diagnostics.push(CompatDiagnostic {
            code: "COMPAT-TPM-DEGRADED".to_string(),
            severity: match req.policy {
                PolicyMode::Automatic => DiagnosticSeverity::Adaptation,
                PolicyMode::Strict if assisted_bypass_configured => DiagnosticSeverity::Adaptation,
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
                if bypass_tpm || bypass_secboot || bypass_ram {
                    auxiliary_media.push(AuxMediaPlan::Win11UnattendIso {
                        bypass_tpm,
                        bypass_secboot,
                        bypass_ram,
                        bypass_cpu: true,
                    });
                    emit_win11_assist_adaptation(
                        diagnostics,
                        bypass_tpm,
                        bypass_secboot,
                        bypass_ram,
                    );
                }
            } else if is_win11_by_profile {
                let bypass_tpm =
                    tpm_degraded && guest.tpm2 == SecurityRequirement::RequiredOrAssistedBypass;
                let bypass_secboot = secure_boot_degraded
                    && guest.secure_boot == SecurityRequirement::RequiredOrAssistedBypass;
                if bypass_tpm || bypass_secboot || bypass_ram {
                    auxiliary_media.push(AuxMediaPlan::Win11UnattendIso {
                        bypass_tpm,
                        bypass_secboot,
                        bypass_ram,
                        bypass_cpu: true,
                    });
                    emit_win11_assist_adaptation(
                        diagnostics,
                        bypass_tpm,
                        bypass_secboot,
                        bypass_ram,
                    );
                }
            }
        }
    }

    record_axis_decision(
        trace,
        "tpm",
        Some(chosen_id),
        Some(chosen_rank.rank),
        into_runner_ups(survivors),
        rejected,
    );

    (tpm_plan, auxiliary_media)
}

fn emit_win11_assist_adaptation(
    diagnostics: &mut Vec<CompatDiagnostic>,
    bypass_tpm: bool,
    bypass_secboot: bool,
    bypass_ram: bool,
) {
    let mut bypassed = Vec::new();
    if bypass_tpm {
        bypassed.push("TPM 2.0");
    }
    if bypass_secboot {
        bypassed.push("Secure Boot");
    }
    if bypass_ram {
        bypassed.push("RAM (< 4096 MiB)");
    }
    bypassed.push("CPU");
    diagnostics.push(CompatDiagnostic {
        code: "COMPAT-WIN11-ASSIST-ATTACHED".to_string(),
        severity: DiagnosticSeverity::Adaptation,
        confidence: ConfidenceTier::Confirmed,
        summary_key: "compat.win11_assist.attached".to_string(),
        detail: format!(
            "Attaching Windows 11 unattended assist ISO to bypass installer checks: {}.",
            bypassed.join(", ")
        ),
        action: None,
    });
}
