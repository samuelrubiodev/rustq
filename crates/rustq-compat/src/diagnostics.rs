use rustq_core::VmRunState;
use serde::{Deserialize, Serialize};

use crate::kb::KbRegistry;
use crate::kb::schema::{ConfidenceTier, FirmwareDeliveryMatch, PlanSymptomFilter, SymptomSpec};
use crate::plan::{CompatActionKind, FirmwarePlan, LaunchPlan, TpmPlan};
use crate::recovery::RecoveryMutation;

/// Maximum number of sanitized log lines preserved in a [`DiagnosisReport`] excerpt.
pub const MAX_LOG_EXCERPT_LINES: usize = 40;

/// Immutable runtime execution snapshot supplied to Level 2 diagnostics.
#[derive(Debug, Clone)]
pub struct ExecutionSnapshot<'a> {
    pub plan: &'a LaunchPlan,
    pub exit_code: Option<i32>,
    pub elapsed_secs: u64,
    pub qmp_state: Option<VmRunState>,
    pub stderr_lines: Vec<String>,
    pub stdout_lines: Vec<String>,
}

/// Splits runner-tagged log lines (`[stderr] ...` / `[stdout] ...`) into `(stderr, stdout)`.
///
/// Untagged lines default to `stderr` so unexpected runtime diagnostics are never dropped.
pub fn split_tagged_logs(lines: &[String]) -> (Vec<String>, Vec<String>) {
    let mut stderr = Vec::new();
    let mut stdout = Vec::new();

    for line in lines {
        let trimmed = line.trim_start();
        if let Some(rest) = strip_ascii_prefix_ignore_case(trimmed, "[stderr]") {
            stderr.push(rest.strip_prefix(' ').unwrap_or(rest).to_string());
        } else if let Some(rest) = strip_ascii_prefix_ignore_case(trimmed, "[stdout]") {
            stdout.push(rest.strip_prefix(' ').unwrap_or(rest).to_string());
        } else {
            stderr.push(line.clone());
        }
    }

    (stderr, stdout)
}

fn strip_ascii_prefix_ignore_case<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    if s.len() < prefix.len() || !s.is_char_boundary(prefix.len()) {
        return None;
    }
    let head = &s[..prefix.len()];
    if head.eq_ignore_ascii_case(prefix) {
        Some(&s[prefix.len()..])
    } else {
        None
    }
}

/// Certainty level of a diagnosed runtime cause.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CauseCertainty {
    Unknown,
    Possible,
    Confirmed,
}

/// Concrete runtime evidence item matched during Level 2 diagnosis.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DiagnosticEvidence {
    FatalStderr {
        pattern: String,
        matched_line: String,
    },
    StderrMatch {
        pattern: String,
        matched_line: String,
    },
    StdoutMatch {
        pattern: String,
        matched_line: String,
    },
    ExitCode {
        code: i32,
    },
    BootStall {
        elapsed_secs: u64,
        threshold_secs: u64,
    },
}

/// A diagnosed root cause backed by runtime evidence and a KB rule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiagnosedCause {
    pub rule_id: String,
    pub confidence: ConfidenceTier,
    pub certainty: CauseCertainty,
    pub summary_key: String,
    pub detail: String,
    pub evidence: Vec<DiagnosticEvidence>,
    pub suggested_action: Option<CompatActionKind>,
    pub suggested_mutations: Vec<RecoveryMutation>,
}

/// Output of Level 2 evidence-based diagnostics.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiagnosisReport {
    pub overall_certainty: CauseCertainty,
    pub causes: Vec<DiagnosedCause>,
    pub investigative_notes: Vec<String>,
    pub last_error_line: Option<String>,
    pub sanitized_log_excerpt: Vec<String>,
}

/// Evaluates all KB symptom rules against an [`ExecutionSnapshot`].
///
/// Enforces strict `ConfidenceTier` guardrails:
/// - `ConfidenceTier::Confirmed`: emits `Confirmed` on fatal stderr or (`plan_requires` + log match);
///   otherwise `Possible`.
/// - `ConfidenceTier::Reproduced`: capped at `CauseCertainty::Possible`.
/// - `ConfidenceTier::Hypothesis`: never enters `causes` and never elevates certainty; recorded
///   only in `investigative_notes`.
pub fn diagnose(kb: &KbRegistry, snapshot: &ExecutionSnapshot<'_>) -> DiagnosisReport {
    let mut causes = Vec::new();
    let mut investigative_notes = Vec::new();

    for rule in kb.rules() {
        let Some(symptom) = &rule.symptom else {
            continue;
        };

        if let Some(filter) = &symptom.plan_requires
            && !matches_plan_filter(filter, snapshot.plan)
        {
            continue;
        }

        let eval = evaluate_symptom(symptom, snapshot);
        if eval.evidence.is_empty() {
            continue;
        }

        // If a symptom defines log or boot-stall signals in addition to exit codes,
        // require at least one log or boot-stall signal so a generic exit code alone
        // cannot trigger a false positive.
        let has_primary_signals = !symptom.fatal_stderr_any.is_empty()
            || !symptom.stderr_contains_any.is_empty()
            || !symptom.stdout_contains_any.is_empty()
            || symptom.boot_stall_after_secs.is_some();
        if has_primary_signals && !eval.has_fatal_stderr && !eval.has_log_match && !eval.has_stall {
            continue;
        }

        match rule.confidence {
            ConfidenceTier::Hypothesis => {
                investigative_notes.push(format!(
                    "[{}] {}: {}",
                    rule.id, symptom.summary_key, rule.description
                ));
            }
            ConfidenceTier::Reproduced => {
                causes.push(DiagnosedCause {
                    rule_id: rule.id.clone(),
                    confidence: rule.confidence,
                    certainty: CauseCertainty::Possible,
                    summary_key: symptom.summary_key.clone(),
                    detail: rule.description.clone(),
                    evidence: eval.evidence,
                    suggested_action: symptom.suggested_action,
                    suggested_mutations: symptom
                        .suggested_mutations
                        .iter()
                        .map(|h| h.to_mutation())
                        .collect(),
                });
            }
            ConfidenceTier::Confirmed => {
                let certainty = if eval.has_fatal_stderr
                    || (symptom.plan_requires.is_some() && eval.has_log_match)
                {
                    CauseCertainty::Confirmed
                } else {
                    CauseCertainty::Possible
                };
                causes.push(DiagnosedCause {
                    rule_id: rule.id.clone(),
                    confidence: rule.confidence,
                    certainty,
                    summary_key: symptom.summary_key.clone(),
                    detail: rule.description.clone(),
                    evidence: eval.evidence,
                    suggested_action: symptom.suggested_action,
                    suggested_mutations: symptom
                        .suggested_mutations
                        .iter()
                        .map(|h| h.to_mutation())
                        .collect(),
                });
            }
        }
    }

    // Deterministic ordering: Confirmed first, then Possible, tie-broken by rule_id.
    causes.sort_by(|a, b| {
        b.certainty
            .cmp(&a.certainty)
            .then_with(|| a.rule_id.cmp(&b.rule_id))
    });

    let overall_certainty = causes
        .iter()
        .map(|c| c.certainty)
        .max()
        .unwrap_or(CauseCertainty::Unknown);

    let last_error_line = snapshot
        .stderr_lines
        .iter()
        .rev()
        .map(|line| line.trim())
        .find(|line| !line.is_empty())
        .map(sanitize_log_line);

    let log_source = if !snapshot.stderr_lines.is_empty() {
        &snapshot.stderr_lines
    } else {
        &snapshot.stdout_lines
    };
    let sanitized_log_excerpt = sanitize_logs_for_issue(log_source, MAX_LOG_EXCERPT_LINES);

    DiagnosisReport {
        overall_certainty,
        causes,
        investigative_notes,
        last_error_line,
        sanitized_log_excerpt,
    }
}

struct SymptomEval {
    evidence: Vec<DiagnosticEvidence>,
    has_fatal_stderr: bool,
    has_log_match: bool,
    has_stall: bool,
}

fn evaluate_symptom(symptom: &SymptomSpec, snapshot: &ExecutionSnapshot<'_>) -> SymptomEval {
    let mut evidence = Vec::new();
    let mut has_fatal_stderr = false;
    let mut has_log_match = false;
    let mut has_stall = false;

    for pattern in &symptom.fatal_stderr_any {
        if let Some(line) = find_matching_line(&snapshot.stderr_lines, pattern) {
            has_fatal_stderr = true;
            evidence.push(DiagnosticEvidence::FatalStderr {
                pattern: pattern.clone(),
                matched_line: sanitize_log_line(line),
            });
        }
    }

    for pattern in &symptom.stderr_contains_any {
        if let Some(line) = find_matching_line(&snapshot.stderr_lines, pattern) {
            has_log_match = true;
            evidence.push(DiagnosticEvidence::StderrMatch {
                pattern: pattern.clone(),
                matched_line: sanitize_log_line(line),
            });
        }
    }

    for pattern in &symptom.stdout_contains_any {
        if let Some(line) = find_matching_line(&snapshot.stdout_lines, pattern) {
            has_log_match = true;
            evidence.push(DiagnosticEvidence::StdoutMatch {
                pattern: pattern.clone(),
                matched_line: sanitize_log_line(line),
            });
        }
    }

    if let Some(code) = snapshot.exit_code
        && symptom.exit_codes.contains(&code)
    {
        evidence.push(DiagnosticEvidence::ExitCode { code });
    }

    if let Some(threshold) = symptom.boot_stall_after_secs {
        let is_clean_exit = snapshot.exit_code == Some(0);
        let is_paused = snapshot.qmp_state == Some(VmRunState::Paused);
        if !is_clean_exit && !is_paused && snapshot.elapsed_secs >= threshold {
            has_stall = true;
            evidence.push(DiagnosticEvidence::BootStall {
                elapsed_secs: snapshot.elapsed_secs,
                threshold_secs: threshold,
            });
        }
    }

    SymptomEval {
        evidence,
        has_fatal_stderr,
        has_log_match,
        has_stall,
    }
}

fn matches_plan_filter(filter: &PlanSymptomFilter, plan: &LaunchPlan) -> bool {
    if let Some(accel) = filter.accelerator
        && plan.accelerator != accel
    {
        return false;
    }

    if !filter.cpu_models_any.is_empty()
        && !filter
            .cpu_models_any
            .iter()
            .any(|m| m.eq_ignore_ascii_case(&plan.cpu.model))
    {
        return false;
    }

    if let Some(expected_delivery) = filter.firmware_delivery {
        let actual_delivery = match plan.firmware {
            FirmwarePlan::LegacyBios => FirmwareDeliveryMatch::LegacyBios,
            FirmwarePlan::SplitPflash { .. } => FirmwareDeliveryMatch::SplitPflash,
            FirmwarePlan::CombinedBios { .. } => FirmwareDeliveryMatch::CombinedBios,
        };
        if actual_delivery != expected_delivery {
            return false;
        }
    }

    if let Some(expected_tpm) = filter.tpm_enabled {
        let actual_tpm = !matches!(plan.tpm, TpmPlan::Disabled);
        if actual_tpm != expected_tpm {
            return false;
        }
    }

    if let Some(expected_hv) = filter.hyperv_enabled {
        let actual_hv = plan.cpu.enabled_flags.iter().any(|f| f.starts_with("hv_"))
            || plan.cpu.properties.keys().any(|k| k.starts_with("hv_"));
        if actual_hv != expected_hv {
            return false;
        }
    }

    if let Some(expected_irqchip_off) = filter.whpx_irqchip_off
        && plan.whpx_irqchip_off != expected_irqchip_off
    {
        return false;
    }

    if let Some(expected_arch) = filter.guest_arch
        && plan.architecture != expected_arch
    {
        return false;
    }

    true
}

fn find_matching_line<'a>(lines: &'a [String], pattern: &str) -> Option<&'a str> {
    let needle = pattern.to_ascii_lowercase();
    lines
        .iter()
        .find(|line| line.to_ascii_lowercase().contains(&needle))
        .map(String::as_str)
}

/// Redacts OS user home directory usernames from a single log line using pure `std`.
///
/// Redacts Windows (`C:\Users\<name>`, `C:/Users/<name>`), Linux (`/home/<name>`),
/// and macOS (`/Users/<name>`) paths into `<USER>`.
pub fn sanitize_log_line(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let bytes = line.as_bytes();
    let mut i = 0;

    while i < bytes.len() {
        // Check Windows drive-letter user path: `<A-Za-z>:\Users\` or `<A-Za-z>:/Users/`
        if let Some(prefix_len) = match_windows_users_prefix(line, i) {
            out.push_str(&line[i..i + prefix_len]);
            out.push_str("<USER>");
            i += prefix_len;
            i = skip_username_segment(line, i);
            continue;
        }

        // Check POSIX user paths: `/home/` or `/Users/`
        if let Some(prefix_len) = match_posix_users_prefix(line, i) {
            out.push_str(&line[i..i + prefix_len]);
            out.push_str("<USER>");
            i += prefix_len;
            i = skip_username_segment(line, i);
            continue;
        }

        let ch = line[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }

    out
}

/// Sanitizes and trims the last `max_lines` non-empty log lines for safe bug/issue reporting.
pub fn sanitize_logs_for_issue(lines: &[String], max_lines: usize) -> Vec<String> {
    if max_lines == 0 {
        return Vec::new();
    }
    let non_empty: Vec<&str> = lines
        .iter()
        .map(|s| s.trim_end())
        .filter(|s| !s.trim().is_empty())
        .collect();
    let start = non_empty.len().saturating_sub(max_lines);
    non_empty[start..]
        .iter()
        .map(|line| sanitize_log_line(line))
        .collect()
}

fn match_windows_users_prefix(line: &str, start: usize) -> Option<usize> {
    let rest = line.get(start..)?;
    let bytes = rest.as_bytes();
    if bytes.len() < 9 {
        return None;
    }
    if !bytes[0].is_ascii_alphabetic() || bytes[1] != b':' {
        return None;
    }
    let sep = bytes[2];
    if sep != b'\\' && sep != b'/' {
        return None;
    }
    if !rest.get(3..8)?.eq_ignore_ascii_case("users") {
        return None;
    }
    if bytes[8] != b'\\' && bytes[8] != b'/' {
        return None;
    }
    // Require a non-empty username segment immediately following the separator.
    if skip_username_segment(line, start + 9) == start + 9 {
        return None;
    }
    Some(9)
}

fn match_posix_users_prefix(line: &str, start: usize) -> Option<usize> {
    let rest = line.get(start..)?;
    // Avoid matching inside a Windows `C:/Users/` prefix (already handled above) or mid-word paths.
    if start > 0 {
        let prev = line.as_bytes()[start - 1];
        if prev.is_ascii_alphanumeric() || prev == b':' {
            return None;
        }
    }
    for prefix in ["/home/", "/Users/"] {
        if rest.len() > prefix.len()
            && rest.is_char_boundary(prefix.len())
            && &rest[..prefix.len()] == prefix
            && skip_username_segment(line, start + prefix.len()) > start + prefix.len()
        {
            return Some(prefix.len());
        }
    }
    None
}

fn skip_username_segment(line: &str, mut idx: usize) -> usize {
    let bytes = line.as_bytes();
    while idx < bytes.len() {
        let b = bytes[idx];
        if b == b'/'
            || b == b'\\'
            || b.is_ascii_whitespace()
            || matches!(b, b'"' | b'\'' | b',' | b';' | b')' | b']' | b'}' | b'>')
        {
            break;
        }
        let ch = line[idx..].chars().next().unwrap();
        idx += ch.len_utf8();
    }
    idx
}
