use std::collections::{BTreeMap, BTreeSet};

use crate::contract::AcceleratorContract;
use crate::plan::CpuPlan;
use crate::solver::cpu_catalog::CpuCatalogEntry;

/// Composes a deterministic `CpuPlan` with mutual cancellation between enabled and disabled flags.
pub fn compose_cpu_plan(
    entry: &CpuCatalogEntry,
    contract: &AcceleratorContract,
    kb_stripped_flags: &[String],
    enable_hyperv: bool,
) -> CpuPlan {
    let mut enabled_flags: BTreeSet<String> = BTreeSet::new();
    let mut disabled_flags: BTreeSet<String> = BTreeSet::new();
    let mut properties: BTreeMap<String, String> = BTreeMap::new();

    for flag in contract.baseline_disabled_cpu_flags {
        disabled_flags.insert((*flag).to_string());
    }

    if contract.strip_tsx_if_exposed && entry.exposes_tsx {
        disabled_flags.insert("hle".to_string());
        disabled_flags.insert("rtm".to_string());
    }

    for flag in kb_stripped_flags {
        let trimmed = flag.trim().trim_start_matches('-').trim_start_matches('+');
        if !trimmed.is_empty() {
            disabled_flags.insert(trimmed.to_string());
        }
    }

    if contract.supports_hyperv_enlightenments && enable_hyperv {
        enabled_flags.insert("hv_relaxed".to_string());
        enabled_flags.insert("hv_vapic".to_string());
        properties.insert("hv_spinlocks".to_string(), "0x1fff".to_string());
    }

    // Mutual cancellation: explicitly enabled flags remove any matching disabled flag.
    for flag in &enabled_flags {
        disabled_flags.remove(flag);
    }

    CpuPlan {
        model: entry.qemu_name.to_string(),
        enabled_flags,
        disabled_flags,
        properties,
    }
}
