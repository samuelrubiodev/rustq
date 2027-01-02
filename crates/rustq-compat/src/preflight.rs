use crate::facts::{HostOsInfo, KvmAccessState, TriState};
use crate::guest::GuestRequirements;
use crate::kb::schema::ConfidenceTier;
use crate::plan::{CompatActionKind, CompatDiagnostic, CompatRequest, DiagnosticSeverity};

/// Level-1 structural pre-flight checks (memory, vCPU bounds, host hypervisor hints).
pub fn run_preflight_checks(
    req: &CompatRequest<'_>,
    guest: &GuestRequirements,
    diagnostics: &mut Vec<CompatDiagnostic>,
) {
    let mem = &req.host.memory;
    if let Some(total) = mem.total_mib
        && total > 0
        && u64::from(req.spec.memory_mib) > total
    {
        diagnostics.push(CompatDiagnostic {
            code: "PREFLIGHT-MEM-EXCEEDS-TOTAL".to_string(),
            severity: DiagnosticSeverity::Blocker,
            confidence: ConfidenceTier::Confirmed,
            summary_key: "compat.preflight.memory_exceeds_total".to_string(),
            detail: format!(
                "Requested {} MiB RAM exceeds host total {total} MiB.",
                req.spec.memory_mib
            ),
            action: None,
        });
    } else if let Some(avail) = mem.available_mib {
        let threshold = avail.saturating_mul(90) / 100;
        if avail > 0 && u64::from(req.spec.memory_mib) > threshold {
            diagnostics.push(CompatDiagnostic {
                code: "PREFLIGHT-MEM-PRESSURE".to_string(),
                severity: DiagnosticSeverity::Warning,
                confidence: ConfidenceTier::Confirmed,
                summary_key: "compat.preflight.memory_pressure".to_string(),
                detail: format!(
                    "Requested {} MiB RAM exceeds 90% of currently available host RAM ({avail} MiB).",
                    req.spec.memory_mib
                ),
                action: None,
            });
        }
    }

    if req.spec.memory_mib < guest.min_ram_mib {
        diagnostics.push(CompatDiagnostic {
            code: "PREFLIGHT-MEM-BELOW-GUEST-MIN".to_string(),
            severity: DiagnosticSeverity::Warning,
            confidence: ConfidenceTier::Confirmed,
            summary_key: "compat.preflight.memory_below_guest_min".to_string(),
            detail: format!(
                "Configured {} MiB RAM is below recommended minimum ({} MiB) for {:?}.",
                req.spec.memory_mib, guest.min_ram_mib, guest.profile
            ),
            action: None,
        });
    }

    if req.spec.cpu_cores < guest.min_vcpus {
        diagnostics.push(CompatDiagnostic {
            code: "PREFLIGHT-VCPU-BELOW-GUEST-MIN".to_string(),
            severity: DiagnosticSeverity::Warning,
            confidence: ConfidenceTier::Confirmed,
            summary_key: "compat.preflight.vcpu_below_guest_min".to_string(),
            detail: format!(
                "Configured {} vCPU(s) is below recommended minimum ({}) for {:?}.",
                req.spec.cpu_cores, guest.min_vcpus, guest.profile
            ),
            action: None,
        });
    }

    if req.host.cpu.logical_cpus > 0 && req.spec.cpu_cores > req.host.cpu.logical_cpus {
        diagnostics.push(CompatDiagnostic {
            code: "PREFLIGHT-VCPU-OVERCOMMIT".to_string(),
            severity: DiagnosticSeverity::Warning,
            confidence: ConfidenceTier::Confirmed,
            summary_key: "compat.preflight.vcpu_overcommit".to_string(),
            detail: format!(
                "Configured {} vCPUs exceeds host logical CPU count ({}).",
                req.spec.cpu_cores, req.host.cpu.logical_cpus
            ),
            action: None,
        });
    }

    match &req.host.os {
        HostOsInfo::Linux {
            kvm_access: KvmAccessState::PermissionDenied,
            ..
        } => {
            diagnostics.push(CompatDiagnostic {
                code: "PREFLIGHT-KVM-PERMISSIONS".to_string(),
                severity: DiagnosticSeverity::Warning,
                confidence: ConfidenceTier::Confirmed,
                summary_key: "compat.preflight.kvm_permission_denied".to_string(),
                detail: "Host KVM device exists but is not accessible; add your user to the 'kvm' group."
                    .to_string(),
                action: Some(CompatActionKind::FixKvmPermissionsGuide),
            });
        }
        HostOsInfo::Windows {
            whpx_enabled: TriState::No,
            ..
        } => {
            diagnostics.push(CompatDiagnostic {
                code: "PREFLIGHT-WHPX-DISABLED".to_string(),
                severity: DiagnosticSeverity::Warning,
                confidence: ConfidenceTier::Confirmed,
                summary_key: "compat.preflight.whpx_disabled".to_string(),
                detail: "Windows Hypervisor Platform (WHPX) appears disabled; enable it in Windows Features for hardware acceleration."
                    .to_string(),
                action: Some(CompatActionKind::EnableWhpxGuide),
            });
        }
        _ => {}
    }

    if req.spec.clipboard_sharing && !req.qemu.has_chardev_qemu_vdagent {
        diagnostics.push(CompatDiagnostic {
            code: "PREFLIGHT-CLIPBOARD-VDAGENT-MISSING".to_string(),
            severity: DiagnosticSeverity::Info,
            confidence: ConfidenceTier::Confirmed,
            summary_key: "compat.preflight.clipboard_vdagent_missing".to_string(),
            detail: "Clipboard sharing is enabled, but this QEMU build does not include the 'qemu-vdagent' chardev; bidirectional clipboard sync is disabled for this launch.".to_string(),
            action: None,
        });
    }
}
