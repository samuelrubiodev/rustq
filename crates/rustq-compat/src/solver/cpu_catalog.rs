use rustq_core::{Architecture, CpuModelPreset};

use crate::contract::AcceleratorContract;
use crate::facts::{HostFacts, IsaLevel};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CatalogIsa {
    Fixed(IsaLevel),
    HostInherited,
    HostOrMax,
}

/// Physical capability metadata for each candidate CPU model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CpuCatalogEntry {
    pub qemu_name: &'static str,
    pub preset: Option<CpuModelPreset>,
    pub arch: Architecture,
    pub isa: CatalogIsa,
    pub is_passthrough: bool,
    pub exposes_tsx: bool,
    pub base_perf: i16,
    pub tie: i16,
}

impl CpuCatalogEntry {
    pub fn effective_isa(&self, host: &HostFacts, contract: &AcceleratorContract) -> IsaLevel {
        match self.isa {
            CatalogIsa::Fixed(level) => level,
            CatalogIsa::HostInherited => host.cpu.isa_level,
            CatalogIsa::HostOrMax => {
                if contract.enforces_host_isa_ceiling {
                    host.cpu.isa_level
                } else {
                    match self.arch {
                        Architecture::X86_64 => IsaLevel::X86V4,
                        Architecture::Aarch64 => IsaLevel::Arm64V9,
                    }
                }
            }
        }
    }
}

pub const CPU_CATALOG: &[CpuCatalogEntry] = &[
    CpuCatalogEntry {
        qemu_name: "host",
        preset: Some(CpuModelPreset::Host),
        arch: Architecture::X86_64,
        isa: CatalogIsa::HostInherited,
        is_passthrough: true,
        exposes_tsx: false,
        base_perf: 100,
        tie: 10,
    },
    CpuCatalogEntry {
        qemu_name: "max",
        preset: Some(CpuModelPreset::Max),
        arch: Architecture::X86_64,
        isa: CatalogIsa::HostOrMax,
        is_passthrough: false,
        exposes_tsx: false,
        base_perf: 80,
        tie: 9,
    },
    CpuCatalogEntry {
        qemu_name: "Skylake-Client",
        preset: Some(CpuModelPreset::SkylakeClient),
        arch: Architecture::X86_64,
        isa: CatalogIsa::Fixed(IsaLevel::X86V3),
        is_passthrough: false,
        exposes_tsx: true,
        base_perf: 70,
        tie: 8,
    },
    CpuCatalogEntry {
        qemu_name: "Broadwell",
        preset: None,
        arch: Architecture::X86_64,
        isa: CatalogIsa::Fixed(IsaLevel::X86V3),
        is_passthrough: false,
        exposes_tsx: true,
        base_perf: 65,
        tie: 7,
    },
    CpuCatalogEntry {
        qemu_name: "Haswell",
        preset: Some(CpuModelPreset::Haswell),
        arch: Architecture::X86_64,
        isa: CatalogIsa::Fixed(IsaLevel::X86V3),
        is_passthrough: false,
        exposes_tsx: true,
        base_perf: 60,
        tie: 6,
    },
    CpuCatalogEntry {
        qemu_name: "Westmere",
        preset: Some(CpuModelPreset::Westmere),
        arch: Architecture::X86_64,
        isa: CatalogIsa::Fixed(IsaLevel::X86V2),
        is_passthrough: false,
        exposes_tsx: false,
        base_perf: 50,
        tie: 5,
    },
    CpuCatalogEntry {
        qemu_name: "Nehalem",
        preset: Some(CpuModelPreset::Nehalem),
        arch: Architecture::X86_64,
        isa: CatalogIsa::Fixed(IsaLevel::X86V2),
        is_passthrough: false,
        exposes_tsx: false,
        base_perf: 40,
        tie: 4,
    },
    CpuCatalogEntry {
        qemu_name: "qemu64",
        preset: Some(CpuModelPreset::Qemu64),
        arch: Architecture::X86_64,
        isa: CatalogIsa::Fixed(IsaLevel::X86V1),
        is_passthrough: false,
        exposes_tsx: false,
        base_perf: 20,
        tie: 3,
    },
    CpuCatalogEntry {
        qemu_name: "host",
        preset: Some(CpuModelPreset::Host),
        arch: Architecture::Aarch64,
        isa: CatalogIsa::HostInherited,
        is_passthrough: true,
        exposes_tsx: false,
        base_perf: 100,
        tie: 10,
    },
    CpuCatalogEntry {
        qemu_name: "max",
        preset: Some(CpuModelPreset::Max),
        arch: Architecture::Aarch64,
        isa: CatalogIsa::HostOrMax,
        is_passthrough: false,
        exposes_tsx: false,
        base_perf: 80,
        tie: 9,
    },
    CpuCatalogEntry {
        qemu_name: "cortex-a72",
        preset: None,
        arch: Architecture::Aarch64,
        isa: CatalogIsa::Fixed(IsaLevel::Arm64V8),
        is_passthrough: false,
        exposes_tsx: false,
        base_perf: 50,
        tie: 5,
    },
];

pub fn catalog_for_arch(arch: Architecture) -> impl Iterator<Item = &'static CpuCatalogEntry> {
    CPU_CATALOG.iter().filter(move |entry| entry.arch == arch)
}
