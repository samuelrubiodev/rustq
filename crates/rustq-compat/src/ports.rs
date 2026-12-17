use std::sync::Arc;

use rustq_core::{Architecture, CoreResult, QemuInstallation, VmProcessInfo, VmSpec};

use crate::diagnostics::{DiagnosisReport, ExecutionSnapshot};
use crate::facts::{HostFacts, IsoFacts, QemuFacts};
use crate::plan::{CompatRequest, CompatResolution, LaunchPlan};
use crate::recovery::RecoverySession;

/// Provides immutable host hardware, OS, and hypervisor facts.
pub trait HostFactsProvider: Send + Sync {
    fn host_facts(&self) -> HostFacts;
}

/// Probes live QEMU binary capabilities (cached by binary fingerprint).
pub trait QemuFactsProber: Send + Sync {
    fn probe(&self, installation: &QemuInstallation, arch: Architecture) -> QemuFacts;
}

/// Inspects an installation ISO image without loading the full file into memory.
pub trait IsoInspector: Send + Sync {
    fn inspect(&self, iso_path: &std::path::Path) -> IsoFacts;
}

/// Pure compatibility solver, diagnostics, and recovery engine interface.
pub trait CompatEngine: Send + Sync {
    fn resolve(&self, req: &CompatRequest<'_>) -> CompatResolution;

    fn diagnose(&self, snapshot: &ExecutionSnapshot<'_>) -> DiagnosisReport;

    fn start_recovery(
        &self,
        baseline_spec: VmSpec,
        diagnosis: &DiagnosisReport,
        resolution: &CompatResolution,
    ) -> RecoverySession;
}

/// Launches or previews a VM directly from a resolved [`LaunchPlan`].
pub trait PlannedVmLauncher: Send + Sync {
    fn start_with_plan(
        &self,
        installation: &QemuInstallation,
        plan: &LaunchPlan,
    ) -> CoreResult<VmProcessInfo>;

    fn preview_plan(
        &self,
        installation: Option<&QemuInstallation>,
        plan: &LaunchPlan,
    ) -> CoreResult<String>;
}

/// Dependency-injected compatibility services container wired in `rustq-desktop`.
#[derive(Clone)]
pub struct CompatServices {
    pub host_facts: Arc<dyn HostFactsProvider>,
    pub qemu_prober: Arc<dyn QemuFactsProber>,
    pub iso_inspector: Arc<dyn IsoInspector>,
    pub engine: Arc<dyn CompatEngine>,
    pub planned_launcher: Arc<dyn PlannedVmLauncher>,
}
