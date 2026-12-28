use std::collections::BTreeSet;
use std::path::PathBuf;

use rustq_core::{AcceleratorKind, Architecture, GuestOsProfile};
use serde::{Deserialize, Serialize};

/// Lightweight semantic version without external crate dependencies.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Default,
)]
pub struct SemVer {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
}

impl SemVer {
    pub const fn new(major: u32, minor: u32, patch: u32) -> Self {
        Self {
            major,
            minor,
            patch,
        }
    }

    /// Parses strings such as `"9.2.0"`, `"11.1.0-rc1"`, `"10.0"`, or `"QEMU emulator version 11.1.0 (v11.1.0)"`.
    pub fn parse(raw: &str) -> Option<Self> {
        let token = raw
            .split(|c: char| !(c.is_ascii_digit() || c == '.'))
            .find(|s| s.contains('.') && s.chars().next().is_some_and(|c| c.is_ascii_digit()))?;
        let mut parts = token.split('.');
        let major: u32 = parts.next()?.parse().ok()?;
        let minor: u32 = parts.next()?.parse().ok()?;
        let patch: u32 = parts.next().and_then(|p| p.parse().ok()).unwrap_or(0);
        Some(Self {
            major,
            minor,
            patch,
        })
    }
}

impl std::fmt::Display for SemVer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum CpuVendor {
    Intel,
    Amd,
    Apple,
    Arm,
    #[default]
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum CpuTopology {
    Uniform {
        logical_cpus: u16,
        physical_cores: Option<u16>,
    },
    Hybrid {
        logical_cpus: u16,
        p_cores: Option<u16>,
        e_cores: Option<u16>,
    },
    #[default]
    Unknown,
}

impl CpuTopology {
    pub fn is_hybrid(self) -> bool {
        matches!(self, CpuTopology::Hybrid { .. })
    }

    pub fn is_uniform(self) -> bool {
        matches!(self, CpuTopology::Uniform { .. })
    }
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Default,
)]
#[serde(rename_all = "snake_case")]
pub enum IsaLevel {
    #[default]
    X86V1,
    X86V2,
    X86V3,
    X86V4,
    Arm64V8,
    Arm64V9,
}

impl IsaLevel {
    pub fn is_x86(self) -> bool {
        matches!(
            self,
            IsaLevel::X86V1 | IsaLevel::X86V2 | IsaLevel::X86V3 | IsaLevel::X86V4
        )
    }
}

/// Bitmask of detected host CPU features without external bitflags crates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub struct CpuFeatureBits(pub u64);

impl CpuFeatureBits {
    pub const EMPTY: Self = Self(0);
    pub const SSE4_2: Self = Self(1 << 0);
    pub const POPCNT: Self = Self(1 << 1);
    pub const AES: Self = Self(1 << 2);
    pub const AVX: Self = Self(1 << 3);
    pub const AVX2: Self = Self(1 << 4);
    pub const AVX512F: Self = Self(1 << 5);
    pub const VMX: Self = Self(1 << 6);
    pub const SVM: Self = Self(1 << 7);
    pub const HLE: Self = Self(1 << 8);
    pub const RTM: Self = Self(1 << 9);
    pub const TSC_DEADLINE: Self = Self(1 << 10);
    pub const ARAT: Self = Self(1 << 11);
    pub const SSE3: Self = Self(1 << 12);
    pub const SSSE3: Self = Self(1 << 13);
    pub const SSE4_1: Self = Self(1 << 14);
    pub const CMPXCHG16B: Self = Self(1 << 15);
    pub const BMI1: Self = Self(1 << 16);
    pub const BMI2: Self = Self(1 << 17);
    pub const FMA: Self = Self(1 << 18);
    pub const F16C: Self = Self(1 << 19);
    pub const LZCNT: Self = Self(1 << 20);
    pub const MOVBE: Self = Self(1 << 21);
    pub const XSAVE: Self = Self(1 << 22);
    pub const AVX512BW: Self = Self(1 << 23);
    pub const AVX512CD: Self = Self(1 << 24);
    pub const AVX512DQ: Self = Self(1 << 25);
    pub const AVX512VL: Self = Self(1 << 26);
    pub const LAHF_SAHF: Self = Self(1 << 27);

    pub const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }

    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    pub fn insert(&mut self, other: Self) {
        self.0 |= other.0;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TriState {
    Yes,
    No,
    #[default]
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum KvmAccessState {
    Accessible,
    PermissionDenied,
    DeviceMissing,
    #[default]
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum HostOsInfo {
    Windows {
        build: Option<u32>,
        whpx_enabled: TriState,
    },
    Linux {
        kernel: Option<SemVer>,
        kvm_access: KvmAccessState,
    },
    MacOs {
        version: Option<SemVer>,
        hvf_supported: TriState,
    },
    Other {
        name: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostCpuFacts {
    pub vendor: CpuVendor,
    pub topology: CpuTopology,
    pub isa_level: IsaLevel,
    pub features: CpuFeatureBits,
    pub logical_cpus: u16,
    pub brand_string: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct HostMemoryFacts {
    pub total_mib: Option<u64>,
    pub available_mib: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AcceleratorAvailability {
    Available,
    Unknown { reason: String },
    Unavailable { reason: String },
    PermissionDenied { reason: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AcceleratorProbe {
    pub kind: AcceleratorKind,
    pub availability: AcceleratorAvailability,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostFacts {
    pub os: HostOsInfo,
    pub arch: Architecture,
    pub cpu: HostCpuFacts,
    pub memory: HostMemoryFacts,
    pub accelerators: Vec<AcceleratorProbe>,
}

impl HostFacts {
    pub fn accelerator_probe(&self, kind: AcceleratorKind) -> Option<&AcceleratorProbe> {
        self.accelerators.iter().find(|p| p.kind == kind)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct BinaryFingerprint {
    pub path: PathBuf,
    pub size_bytes: u64,
    pub mtime_unix_secs: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProbeCompleteness {
    Complete,
    Partial { failed_probes: Vec<String> },
    FallbackOnly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub struct AccelBits(pub u8);

impl AccelBits {
    pub const EMPTY: Self = Self(0);
    pub const KVM: Self = Self(1 << 0);
    pub const WHPX: Self = Self(1 << 1);
    pub const HVF: Self = Self(1 << 2);
    pub const TCG: Self = Self(1 << 3);

    pub const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }

    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    pub fn insert(&mut self, other: Self) {
        self.0 |= other.0;
    }

    pub fn supports(self, kind: AcceleratorKind) -> bool {
        match kind {
            AcceleratorKind::Auto => false,
            AcceleratorKind::Kvm => self.contains(Self::KVM),
            AcceleratorKind::Whpx => self.contains(Self::WHPX),
            AcceleratorKind::Hvf => self.contains(Self::HVF),
            AcceleratorKind::Tcg => self.contains(Self::TCG),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub struct DeviceBits(pub u64);

impl DeviceBits {
    pub const EMPTY: Self = Self(0);
    pub const VIRTIO_VGA: Self = Self(1 << 0);
    pub const VIRTIO_GPU_PCI: Self = Self(1 << 1);
    pub const VIRTIO_NET_PCI: Self = Self(1 << 2);
    pub const E1000: Self = Self(1 << 3);
    pub const RTL8139: Self = Self(1 << 4);
    pub const TPM_CRB: Self = Self(1 << 5);
    pub const TPM_TIS: Self = Self(1 << 6);
    pub const TPM_TIS_DEVICE: Self = Self(1 << 7);
    pub const QEMU_XHCI: Self = Self(1 << 8);
    pub const USB_TABLET: Self = Self(1 << 9);
    pub const USB_KBD: Self = Self(1 << 10);
    pub const CFI_PFLASH01: Self = Self(1 << 11);
    pub const VGA: Self = Self(1 << 12);
    pub const BOCHS_DISPLAY: Self = Self(1 << 13);
    pub const RAMFB: Self = Self(1 << 14);
    pub const VIRTIO_SERIAL_PCI: Self = Self(1 << 15);

    pub const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }

    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    pub fn insert(&mut self, other: Self) {
        self.0 |= other.0;
    }

    pub fn contains_by_name(self, name: &str) -> bool {
        match name {
            "virtio-vga" => self.contains(Self::VIRTIO_VGA),
            "virtio-gpu-pci" => self.contains(Self::VIRTIO_GPU_PCI),
            "virtio-net-pci" => self.contains(Self::VIRTIO_NET_PCI),
            "e1000" => self.contains(Self::E1000),
            "rtl8139" => self.contains(Self::RTL8139),
            "tpm-crb" => self.contains(Self::TPM_CRB),
            "tpm-tis" => self.contains(Self::TPM_TIS),
            "tpm-tis-device" => self.contains(Self::TPM_TIS_DEVICE),
            "qemu-xhci" => self.contains(Self::QEMU_XHCI),
            "usb-tablet" => self.contains(Self::USB_TABLET),
            "usb-kbd" => self.contains(Self::USB_KBD),
            "cfi.pflash01" => self.contains(Self::CFI_PFLASH01),
            "VGA" => self.contains(Self::VGA),
            "bochs-display" => self.contains(Self::BOCHS_DISPLAY),
            "ramfb" => self.contains(Self::RAMFB),
            "virtio-serial-pci" => self.contains(Self::VIRTIO_SERIAL_PCI),
            _ => false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub struct TpmBackendBits(pub u8);

impl TpmBackendBits {
    pub const EMPTY: Self = Self(0);
    pub const EMULATOR: Self = Self(1 << 0);
    pub const PASSTHROUGH: Self = Self(1 << 1);

    pub const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }

    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    pub fn insert(&mut self, other: Self) {
        self.0 |= other.0;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub struct DisplayBits(pub u8);

impl DisplayBits {
    pub const EMPTY: Self = Self(0);
    pub const GTK: Self = Self(1 << 0);
    pub const COCOA: Self = Self(1 << 1);
    pub const SDL: Self = Self(1 << 2);
    pub const SPICE: Self = Self(1 << 3);
    pub const VNC: Self = Self(1 << 4);
    pub const NONE: Self = Self(1 << 5);

    pub const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }

    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    pub fn insert(&mut self, other: Self) {
        self.0 |= other.0;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub struct FirmwareDeliveryBits(pub u8);

impl FirmwareDeliveryBits {
    pub const EMPTY: Self = Self(0);
    pub const SPLIT_PFLASH: Self = Self(1 << 0);
    pub const COMBINED_BIOS: Self = Self(1 << 1);

    pub const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }

    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FirmwareMetaSource {
    QemuJsonDescriptor,
    FilenameInference,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FirmwareArtifact {
    pub id: String,
    pub arch: Architecture,
    pub code_path: PathBuf,
    pub vars_template_path: Option<PathBuf>,
    pub secure_boot: bool,
    pub requires_smm: bool,
    pub enrolled_ms_keys: bool,
    pub delivery_modes: FirmwareDeliveryBits,
    pub metadata_source: FirmwareMetaSource,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SwtpmFacts {
    pub binary_path: PathBuf,
    pub version: Option<SemVer>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QemuFacts {
    pub fingerprint: BinaryFingerprint,
    pub version: SemVer,
    pub target_arch: Architecture,
    pub completeness: ProbeCompleteness,
    pub accelerators: AccelBits,
    pub machines: BTreeSet<String>,
    pub cpu_models: BTreeSet<String>,
    pub devices: DeviceBits,
    pub tpm_backends: TpmBackendBits,
    pub displays: DisplayBits,
    pub firmwares: Vec<FirmwareArtifact>,
    pub swtpm: Option<SwtpmFacts>,
    #[serde(default)]
    pub has_chardev_qemu_vdagent: bool,
}

impl QemuFacts {
    /// Returns `true` when the named QEMU capability probe succeeded.
    ///
    /// Returns `false` for `FallbackOnly` or when `probe_name` is listed in
    /// `ProbeCompleteness::Partial { failed_probes }`, preventing failed probes from being
    /// misinterpreted as confirmed absence of a capability.
    pub fn probe_succeeded(&self, probe_name: &str) -> bool {
        match &self.completeness {
            ProbeCompleteness::Complete => true,
            ProbeCompleteness::FallbackOnly => false,
            ProbeCompleteness::Partial { failed_probes } => {
                !failed_probes.iter().any(|p| p == probe_name)
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum IsoInspectionConfidence {
    /// Confirmed via real ISO-9660/UDF structure and/or WIM XML metadata header.
    Verified,
    /// Inferred from Volume ID or filename heuristics when internal metadata is absent/custom.
    Inferred,
    #[default]
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DetectedIsoOs {
    Windows11 {
        build: Option<u32>,
        image_name: Option<String>,
    },
    Windows10 {
        build: Option<u32>,
        image_name: Option<String>,
    },
    WindowsUnknown,
    Linux,
    Bsd,
    #[default]
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct IsoFacts {
    pub fingerprint: Option<BinaryFingerprint>,
    pub detected_os: DetectedIsoOs,
    pub confidence: IsoInspectionConfidence,
    pub volume_id: Option<String>,
    pub has_windows_installer_layout: bool,
    pub has_efi_boot: bool,
    pub wim_build: Option<u32>,
    pub image_name: Option<String>,
}

impl IsoFacts {
    /// Returns `true` when the ISO exposes a Windows installer layout or was detected as Windows.
    pub fn is_windows_installer(&self) -> bool {
        self.has_windows_installer_layout
            || matches!(
                self.detected_os,
                DetectedIsoOs::Windows11 { .. }
                    | DetectedIsoOs::Windows10 { .. }
                    | DetectedIsoOs::WindowsUnknown
            )
    }

    /// Returns `true` when the ISO was classified as Windows 11.
    pub fn is_windows11(&self) -> bool {
        matches!(self.detected_os, DetectedIsoOs::Windows11 { .. })
    }

    /// Maps the detected ISO OS to a suggested [`GuestOsProfile`], when known.
    pub fn suggested_guest_os(&self) -> Option<GuestOsProfile> {
        match self.detected_os {
            DetectedIsoOs::Windows11 { .. } => Some(GuestOsProfile::Windows11),
            DetectedIsoOs::Windows10 { .. } => Some(GuestOsProfile::Windows10),
            DetectedIsoOs::Linux => Some(GuestOsProfile::LinuxModern),
            DetectedIsoOs::Bsd => Some(GuestOsProfile::Bsd),
            DetectedIsoOs::WindowsUnknown | DetectedIsoOs::Unknown => None,
        }
    }
}
