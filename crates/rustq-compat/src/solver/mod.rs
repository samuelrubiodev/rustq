pub mod accelerator;
pub mod candidates;
pub mod constraints;
pub mod cpu;
pub mod cpu_algebra;
pub mod cpu_catalog;
pub mod devices;
pub mod firmware;
pub mod machine;
pub mod rank;
pub mod security;

use crate::contract::AcceleratorContract;
use crate::guest::GuestRequirements;
use crate::kb::KbRegistry;
use crate::plan::{
    AuxMediaPlan, CompatDiagnostic, CompatRequest, CompatResolution, DecisionTrace,
    DiagnosticSeverity, LaunchPlan, LaunchReadiness,
};
use crate::preflight::run_preflight_checks;

/// Executes the pure Level-1 compatibility DAG and returns a deterministic `CompatResolution`.
pub fn solve(kb: &KbRegistry, req: &CompatRequest<'_>) -> CompatResolution {
    let mut diagnostics: Vec<CompatDiagnostic> = Vec::new();
    let mut trace = DecisionTrace::default();

    let guest = GuestRequirements::for_profile(req.spec.guest_os);

    // Axis 1: Accelerator
    let (accelerator, whpx_irqchip_off) =
        accelerator::resolve_accelerator(req, &mut diagnostics, &mut trace);
    let contract = AcceleratorContract::for_kind(accelerator);

    // Evaluate declarative KB rules conditioned on resolved accelerator + facts
    let kb_effects = constraints::evaluate_kb(kb, req, accelerator, contract, &guest, &mut trace);
    diagnostics.extend(kb_effects.diagnostics.iter().cloned());

    // Axis 2: Base Machine
    let base_machine = machine::resolve_machine(req, &mut diagnostics, &mut trace);

    // Axis 3: Firmware (+ derived machine SMM / S3 flags)
    let fw_res = firmware::resolve_firmware(
        req,
        contract,
        &guest,
        &kb_effects,
        base_machine,
        &mut diagnostics,
        &mut trace,
    );

    // Axis 4: Security / TPM & Auxiliary Assist Media
    let firmware_has_secure_boot = constraints::firmware_has_secure_boot(&fw_res.plan);
    let (tpm, auxiliary_media) = security::resolve_security_and_assist(
        req,
        &guest,
        &kb_effects,
        fw_res.secure_boot_degraded,
        firmware_has_secure_boot,
        &mut diagnostics,
        &mut trace,
    );

    // Axis 5: CPU Model + Flag Algebra
    let cpu = cpu::resolve_cpu(
        req,
        contract,
        &guest,
        &kb_effects,
        &mut diagnostics,
        &mut trace,
    );

    // Axis 6: Devices
    let has_win11_assist = auxiliary_media
        .iter()
        .any(|m| matches!(m, AuxMediaPlan::Win11UnattendIso { .. }));
    let devices =
        devices::resolve_devices(req, &guest, has_win11_assist, &mut diagnostics, &mut trace);

    // Axis 7: Structural Preflight Checks
    run_preflight_checks(req, &guest, &mut diagnostics);

    let readiness = compute_readiness(&diagnostics);

    let plan = LaunchPlan {
        vm_id: req.spec.id.clone(),
        vm_name: req.spec.name.clone(),
        architecture: req.spec.architecture,
        accelerator,
        whpx_irqchip_off,
        machine: fw_res.machine,
        cpu,
        firmware: fw_res.plan,
        tpm,
        auxiliary_media,
        devices,
        cpu_cores: req.spec.cpu_cores,
        memory_mib: req.spec.memory_mib,
        disk_path: req.spec.disk_path.clone(),
        disk_format: req.spec.disk_format,
        extra_disks: req.spec.extra_disks.clone(),
        iso_path: req.spec.iso_path.clone(),
        boot_order: req.spec.boot_order,
        extra_args: req.spec.qemu_tuning.extra_args.clone(),
    };

    CompatResolution {
        readiness,
        plan,
        diagnostics,
        trace,
    }
}

fn compute_readiness(diagnostics: &[CompatDiagnostic]) -> LaunchReadiness {
    if diagnostics
        .iter()
        .any(|d| d.severity == DiagnosticSeverity::Blocker)
    {
        LaunchReadiness::Blocked
    } else if diagnostics
        .iter()
        .any(|d| d.severity == DiagnosticSeverity::Adaptation)
    {
        LaunchReadiness::ReadyWithAdaptations
    } else if diagnostics
        .iter()
        .any(|d| d.severity == DiagnosticSeverity::Warning)
    {
        LaunchReadiness::ReadyWithWarnings
    } else {
        LaunchReadiness::Ready
    }
}
