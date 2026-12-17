use std::collections::{HashSet, VecDeque};

use rustq_core::{
    AcceleratorKind, AssistMediaPolicy, CpuModelPreset, FirmwareMode, VmSpec, WhpxIrqchipMode,
};
use serde::{Deserialize, Serialize};

use crate::diagnostics::{CauseCertainty, DiagnosisReport};
use crate::plan::CompatResolution;

/// Maximum number of automatic single-variable recovery attempts per session.
pub const MAX_AUTO_ATTEMPTS: usize = 3;

/// Non-destructive QEMU CLI toggle flags allowed in Level 3 recovery.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SafeToggleFlag {
    NoReboot,
    NoShutdown,
    NoHpet,
    RtcLocaltime,
}

impl SafeToggleFlag {
    /// Returns the QEMU CLI argument tokens for this safe toggle flag.
    pub fn qemu_args(self) -> &'static [&'static str] {
        match self {
            Self::NoReboot => &["-no-reboot"],
            Self::NoShutdown => &["-no-shutdown"],
            Self::NoHpet => &["-no-hpet"],
            Self::RtcLocaltime => &["-rtc", "base=localtime"],
        }
    }
}

/// Type-enforced safe, non-destructive launch overrides for Level 3 recovery.
///
/// By design, no variant can mutate virtual disks, NVRAM paths, VM identity, or
/// guest architecture.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum RecoveryMutation {
    SetCpuModel(CpuModelPreset),
    SetWhpxIrqchip(WhpxIrqchipMode),
    #[serde(rename = "disable_hyperv_enlightenments")]
    DisableHyperVEnlightenments,
    FallbackStandardUefi,
    SwitchAccelerator(AcceleratorKind),
    AttachWin11AssistMedia,
    ToggleSafeFlag(SafeToggleFlag),
}

/// Provenance of a candidate mutation queued in a [`RecoverySession`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RecoverySource {
    DiagnosedRule {
        rule_id: String,
        certainty: CauseCertainty,
    },
    SolverRunnerUp {
        axis: String,
        candidate_id: String,
    },
    ManualOverride,
}

/// A single prioritized recovery mutation ready to be applied to the baseline spec.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecoveryCandidate {
    pub mutation: RecoveryMutation,
    pub source: RecoverySource,
    pub summary_key: String,
}

/// Execution outcome of a single recovery attempt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum AttemptOutcome {
    Pending,
    Succeeded,
    Failed { reason: String },
}

/// Recorded single-variable recovery attempt derived from a fresh clone of `baseline_spec`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecoveryAttempt {
    pub index: usize,
    pub candidate: RecoveryCandidate,
    pub spec: VmSpec,
    pub outcome: AttemptOutcome,
}

/// Applies a single non-destructive [`RecoveryMutation`] onto a fresh clone of `baseline`.
///
/// Returns `None` if the mutation would be a no-op on `baseline`.
/// Never modifies `id`, `name`, `architecture`, `disk_path`, `disk_format`,
/// `disk_size_gib`, or `extra_disks`.
pub fn apply_mutation(baseline: &VmSpec, mutation: &RecoveryMutation) -> Option<VmSpec> {
    let mut next = baseline.clone();
    match mutation {
        RecoveryMutation::SetCpuModel(model) => {
            if baseline.qemu_tuning.cpu_model == *model {
                return None;
            }
            next.qemu_tuning.cpu_model = *model;
        }
        RecoveryMutation::SetWhpxIrqchip(mode) => {
            if baseline.qemu_tuning.whpx_irqchip == *mode {
                return None;
            }
            next.qemu_tuning.whpx_irqchip = *mode;
        }
        RecoveryMutation::DisableHyperVEnlightenments => {
            if !baseline.qemu_tuning.hyperv_enlightenments {
                return None;
            }
            next.qemu_tuning.hyperv_enlightenments = false;
        }
        RecoveryMutation::FallbackStandardUefi => {
            if baseline.firmware == FirmwareMode::Uefi && !baseline.security.secure_boot {
                return None;
            }
            next.firmware = FirmwareMode::Uefi;
            next.security.secure_boot = false;
        }
        RecoveryMutation::SwitchAccelerator(accel) => {
            if baseline.accelerator == *accel {
                return None;
            }
            next.accelerator = *accel;
        }
        RecoveryMutation::AttachWin11AssistMedia => {
            if !baseline.security.secure_boot && !baseline.security.tpm_enabled {
                return None;
            }
            next.security.secure_boot = false;
            next.security.tpm_enabled = false;
            next.security.win11_assist = AssistMediaPolicy::ForceEnable;
        }
        RecoveryMutation::ToggleSafeFlag(flag) => {
            let tokens = flag.qemu_args();
            if contains_arg_sequence(&baseline.qemu_tuning.extra_args, tokens) {
                return None;
            }
            next.qemu_tuning
                .extra_args
                .extend(tokens.iter().map(|s| (*s).to_string()));
        }
    }
    Some(next)
}

fn contains_arg_sequence(args: &[String], needle: &[&str]) -> bool {
    if needle.is_empty() || args.len() < needle.len() {
        return false;
    }
    args.windows(needle.len()).any(|window| {
        window
            .iter()
            .zip(needle.iter())
            .all(|(a, b)| a.eq_ignore_ascii_case(b))
    })
}

/// Stateful, pure Level 3 single-variable recovery session.
///
/// Every attempt is applied directly to a fresh clone of `baseline_spec` (never cumulative),
/// deduplicated with zero cycles, and bounded by `MAX_AUTO_ATTEMPTS`.
#[derive(Debug, Clone)]
pub struct RecoverySession {
    baseline_spec: VmSpec,
    queue: VecDeque<RecoveryCandidate>,
    seen: HashSet<RecoveryMutation>,
    attempts: Vec<RecoveryAttempt>,
    max_attempts: usize,
    committed_spec: Option<VmSpec>,
}

impl RecoverySession {
    /// Creates a new recovery session prioritized as:
    /// 1. Mutations from `Confirmed` diagnosed causes.
    /// 2. Mutations from `Possible` diagnosed causes.
    /// 3. Solver `runner_ups` on `cpu`, `accelerator`, and `firmware` axes.
    ///
    /// Notes from `ConfidenceTier::Hypothesis` rules are never enqueued.
    pub fn new(
        baseline_spec: VmSpec,
        diagnosis: &DiagnosisReport,
        resolution: &CompatResolution,
    ) -> Self {
        let mut session = Self {
            baseline_spec,
            queue: VecDeque::new(),
            seen: HashSet::new(),
            attempts: Vec::new(),
            max_attempts: MAX_AUTO_ATTEMPTS,
            committed_spec: None,
        };

        // Tier 1: Confirmed diagnosed causes.
        for cause in &diagnosis.causes {
            if cause.certainty == CauseCertainty::Confirmed {
                for mutation in &cause.suggested_mutations {
                    session.enqueue_if_effective(RecoveryCandidate {
                        mutation: mutation.clone(),
                        source: RecoverySource::DiagnosedRule {
                            rule_id: cause.rule_id.clone(),
                            certainty: cause.certainty,
                        },
                        summary_key: cause.summary_key.clone(),
                    });
                }
            }
        }

        // Tier 2: Possible diagnosed causes.
        for cause in &diagnosis.causes {
            if cause.certainty == CauseCertainty::Possible {
                for mutation in &cause.suggested_mutations {
                    session.enqueue_if_effective(RecoveryCandidate {
                        mutation: mutation.clone(),
                        source: RecoverySource::DiagnosedRule {
                            rule_id: cause.rule_id.clone(),
                            certainty: cause.certainty,
                        },
                        summary_key: cause.summary_key.clone(),
                    });
                }
            }
        }

        // Tier 3: Solver runner-ups in canonical priority order (cpu -> accelerator -> firmware).
        for axis_name in ["cpu", "accelerator", "firmware"] {
            if let Some(axis) = resolution.trace.axes.iter().find(|a| a.axis == axis_name) {
                for runner_up in &axis.runner_ups {
                    if let Some(mutation) = runner_up_to_mutation(axis_name, &runner_up.id) {
                        session.enqueue_if_effective(RecoveryCandidate {
                            mutation,
                            source: RecoverySource::SolverRunnerUp {
                                axis: axis_name.to_string(),
                                candidate_id: runner_up.id.clone(),
                            },
                            summary_key: format!("compat.recovery.runner_up.{axis_name}"),
                        });
                    }
                }
            }
        }

        session
    }

    fn enqueue_if_effective(&mut self, candidate: RecoveryCandidate) {
        if self.seen.contains(&candidate.mutation) {
            return;
        }
        if apply_mutation(&self.baseline_spec, &candidate.mutation).is_none() {
            return;
        }
        self.seen.insert(candidate.mutation.clone());
        self.queue.push_back(candidate);
    }

    pub fn baseline(&self) -> &VmSpec {
        &self.baseline_spec
    }

    pub fn attempts(&self) -> &[RecoveryAttempt] {
        &self.attempts
    }

    pub fn remaining_candidates(&self) -> Vec<&RecoveryCandidate> {
        self.queue.iter().collect()
    }

    pub fn max_attempts(&self) -> usize {
        self.max_attempts
    }

    pub fn is_exhausted(&self) -> bool {
        self.committed_spec.is_some()
            || self.attempts.len() >= self.max_attempts
            || self.queue.is_empty()
    }

    /// Pops the next queued candidate and applies it onto a fresh clone of `baseline_spec`.
    pub fn next_attempt(&mut self) -> Option<&RecoveryAttempt> {
        if self.is_exhausted() {
            return None;
        }

        while let Some(candidate) = self.queue.pop_front() {
            if let Some(spec) = apply_mutation(&self.baseline_spec, &candidate.mutation) {
                let index = self.attempts.len() + 1;
                self.attempts.push(RecoveryAttempt {
                    index,
                    candidate,
                    spec,
                    outcome: AttemptOutcome::Pending,
                });
                return self.attempts.last();
            }
        }

        None
    }

    /// Records the execution outcome of the most recent pending attempt.
    ///
    /// On [`AttemptOutcome::Succeeded`], stores the attempt's spec as the committed spec.
    pub fn record_outcome(&mut self, outcome: AttemptOutcome) -> bool {
        let Some(last) = self.attempts.last_mut() else {
            return false;
        };
        if last.outcome != AttemptOutcome::Pending {
            return false;
        }
        let succeeded = outcome == AttemptOutcome::Succeeded;
        last.outcome = outcome;
        if succeeded {
            self.committed_spec = Some(last.spec.clone());
        }
        true
    }

    /// Applies an explicit manual user mutation onto a fresh clone of `baseline_spec`,
    /// independent of the automatic attempt cap.
    pub fn apply_manual_mutation(
        &mut self,
        mutation: RecoveryMutation,
        summary_key: impl Into<String>,
    ) -> Option<&RecoveryAttempt> {
        let spec = apply_mutation(&self.baseline_spec, &mutation)?;
        self.seen.insert(mutation.clone());
        let index = self.attempts.len() + 1;
        self.attempts.push(RecoveryAttempt {
            index,
            candidate: RecoveryCandidate {
                mutation,
                source: RecoverySource::ManualOverride,
                summary_key: summary_key.into(),
            },
            spec,
            outcome: AttemptOutcome::Pending,
        });
        self.attempts.last()
    }

    /// Returns the winning `VmSpec` if an attempt has succeeded.
    pub fn commit_spec(&self) -> Option<&VmSpec> {
        self.committed_spec.as_ref()
    }

    /// Clears any committed spec and returns the immutable `baseline_spec`.
    pub fn revert_to_baseline(&mut self) -> &VmSpec {
        self.committed_spec = None;
        &self.baseline_spec
    }
}

fn runner_up_to_mutation(axis: &str, candidate_id: &str) -> Option<RecoveryMutation> {
    match axis {
        "cpu" => parse_cpu_model_preset(candidate_id).map(RecoveryMutation::SetCpuModel),
        "accelerator" => {
            parse_accelerator_kind(candidate_id).map(RecoveryMutation::SwitchAccelerator)
        }
        "firmware" => {
            let lower = candidate_id.to_ascii_lowercase();
            if lower != "legacy-bios" && !lower.contains("secure") {
                Some(RecoveryMutation::FallbackStandardUefi)
            } else {
                None
            }
        }
        _ => None,
    }
}

fn parse_cpu_model_preset(id: &str) -> Option<CpuModelPreset> {
    match id.to_ascii_lowercase().as_str() {
        "westmere" => Some(CpuModelPreset::Westmere),
        "skylake-client" | "skylake_client" => Some(CpuModelPreset::SkylakeClient),
        "haswell" => Some(CpuModelPreset::Haswell),
        "nehalem" => Some(CpuModelPreset::Nehalem),
        "max" => Some(CpuModelPreset::Max),
        "host" => Some(CpuModelPreset::Host),
        "qemu64" => Some(CpuModelPreset::Qemu64),
        _ => None,
    }
}

fn parse_accelerator_kind(id: &str) -> Option<AcceleratorKind> {
    match id.to_ascii_lowercase().as_str() {
        "whpx" => Some(AcceleratorKind::Whpx),
        "kvm" => Some(AcceleratorKind::Kvm),
        "hvf" => Some(AcceleratorKind::Hvf),
        "tcg" => Some(AcceleratorKind::Tcg),
        _ => None,
    }
}
