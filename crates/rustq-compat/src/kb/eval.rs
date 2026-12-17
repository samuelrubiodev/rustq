use rustq_core::{AcceleratorKind, Architecture, GuestOsProfile};

use crate::contract::AcceleratorContract;
use crate::facts::{CpuTopology, HostFacts, HostOsInfo, QemuFacts, SemVer, TpmBackendBits};
use crate::kb::schema::{HostOsMatch, KbRule, Predicate, PredicateAtom, TopologyKindMatch};

/// Evaluation context assembled after the accelerator axis is resolved.
#[derive(Debug, Clone, Copy)]
pub struct KbEvalContext<'a> {
    pub host: &'a HostFacts,
    pub qemu: &'a QemuFacts,
    pub accelerator: AcceleratorKind,
    pub contract: &'a AcceleratorContract,
    pub guest_arch: Architecture,
    pub guest_os: GuestOsProfile,
    pub secure_boot_requested: bool,
    pub tpm_requested: bool,
}

pub fn matches_rule(rule: &KbRule, ctx: &KbEvalContext<'_>) -> bool {
    rule.when
        .as_ref()
        .is_some_and(|pred| eval_predicate(pred, ctx))
}

pub fn eval_predicate(predicate: &Predicate, ctx: &KbEvalContext<'_>) -> bool {
    match predicate {
        Predicate::All { all } => all.iter().all(|p| eval_predicate(p, ctx)),
        Predicate::Any { any } => any.iter().any(|p| eval_predicate(p, ctx)),
        Predicate::Not { not } => !eval_predicate(not, ctx),
        Predicate::Atom(atom) => eval_atom(atom, ctx),
    }
}

fn eval_atom(atom: &PredicateAtom, ctx: &KbEvalContext<'_>) -> bool {
    match atom {
        PredicateAtom::Accelerator(expected) => ctx.accelerator == *expected,
        PredicateAtom::HostOs(expected) => {
            let actual = match ctx.host.os {
                HostOsInfo::Windows { .. } => HostOsMatch::Windows,
                HostOsInfo::Linux { .. } => HostOsMatch::Linux,
                HostOsInfo::MacOs { .. } => HostOsMatch::Macos,
                HostOsInfo::Other { .. } => HostOsMatch::Other,
            };
            actual == *expected
        }
        PredicateAtom::HostArch(expected) => ctx.host.arch == *expected,
        PredicateAtom::GuestArch(expected) => ctx.guest_arch == *expected,
        PredicateAtom::GuestOs(expected) => ctx.guest_os == *expected,
        PredicateAtom::HostCpuVendor(expected) => ctx.host.cpu.vendor == *expected,
        PredicateAtom::HostCpuTopology(expected) => {
            let actual = match ctx.host.cpu.topology {
                CpuTopology::Uniform { .. } => TopologyKindMatch::Uniform,
                CpuTopology::Hybrid { .. } => TopologyKindMatch::Hybrid,
                CpuTopology::Unknown => TopologyKindMatch::Unknown,
            };
            actual == *expected
        }
        PredicateAtom::AcceleratorSupportsSmm(expected) => ctx.contract.supports_smm == *expected,
        PredicateAtom::QemuSupportsTpmEmulator(expected) => {
            ctx.qemu.tpm_backends.contains(TpmBackendBits::EMULATOR) == *expected
        }
        PredicateAtom::QemuVersionGte(ver) => {
            SemVer::parse(ver).is_some_and(|v| ctx.qemu.version >= v)
        }
        PredicateAtom::QemuVersionLt(ver) => {
            SemVer::parse(ver).is_some_and(|v| ctx.qemu.version < v)
        }
        PredicateAtom::SecureBootRequested(expected) => ctx.secure_boot_requested == *expected,
        PredicateAtom::TpmRequested(expected) => ctx.tpm_requested == *expected,
    }
}
