use rustq_core::AcceleratorKind;

/// Static technical invariants isolated per hypervisor backend.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AcceleratorContract {
    pub kind: AcceleratorKind,
    pub requires_same_arch: bool,
    pub supports_host_cpu_passthrough: bool,
    pub enforces_host_isa_ceiling: bool,
    pub supports_smm: bool,
    pub supports_split_pflash: bool,
    pub supports_hyperv_enlightenments: bool,
    pub supports_kernel_irqchip_off: bool,
    pub strip_tsx_if_exposed: bool,
    pub baseline_disabled_cpu_flags: &'static [&'static str],
    pub performance_score: i16,
}

const KVM_CONTRACT: AcceleratorContract = AcceleratorContract {
    kind: AcceleratorKind::Kvm,
    requires_same_arch: true,
    supports_host_cpu_passthrough: true,
    enforces_host_isa_ceiling: true,
    supports_smm: true,
    supports_split_pflash: true,
    supports_hyperv_enlightenments: true,
    supports_kernel_irqchip_off: true,
    strip_tsx_if_exposed: false,
    baseline_disabled_cpu_flags: &[],
    performance_score: 100,
};

const WHPX_CONTRACT: AcceleratorContract = AcceleratorContract {
    kind: AcceleratorKind::Whpx,
    requires_same_arch: true,
    supports_host_cpu_passthrough: false,
    enforces_host_isa_ceiling: true,
    supports_smm: false,
    supports_split_pflash: false,
    supports_hyperv_enlightenments: true,
    supports_kernel_irqchip_off: true,
    strip_tsx_if_exposed: true,
    baseline_disabled_cpu_flags: &["svm", "vmx", "tsc-deadline", "arat"],
    performance_score: 90,
};

const HVF_CONTRACT: AcceleratorContract = AcceleratorContract {
    kind: AcceleratorKind::Hvf,
    requires_same_arch: true,
    supports_host_cpu_passthrough: true,
    enforces_host_isa_ceiling: true,
    supports_smm: false,
    supports_split_pflash: true,
    supports_hyperv_enlightenments: false,
    supports_kernel_irqchip_off: false,
    strip_tsx_if_exposed: false,
    baseline_disabled_cpu_flags: &[],
    performance_score: 100,
};

const TCG_CONTRACT: AcceleratorContract = AcceleratorContract {
    kind: AcceleratorKind::Tcg,
    requires_same_arch: false,
    supports_host_cpu_passthrough: false,
    enforces_host_isa_ceiling: false,
    supports_smm: true,
    supports_split_pflash: true,
    supports_hyperv_enlightenments: false,
    supports_kernel_irqchip_off: false,
    strip_tsx_if_exposed: false,
    baseline_disabled_cpu_flags: &[],
    performance_score: 20,
};

impl AcceleratorContract {
    /// Returns the static contract for a concrete accelerator backend.
    pub const fn for_kind(kind: AcceleratorKind) -> &'static Self {
        match kind {
            AcceleratorKind::Kvm => &KVM_CONTRACT,
            AcceleratorKind::Whpx => &WHPX_CONTRACT,
            AcceleratorKind::Hvf => &HVF_CONTRACT,
            AcceleratorKind::Tcg | AcceleratorKind::Auto => &TCG_CONTRACT,
        }
    }
}
