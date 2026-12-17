use std::collections::HashSet;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::error::{CoreError, CoreResult};

/// Supported UI languages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum AppLanguage {
    #[default]
    Es,
    En,
}

impl AppLanguage {
    pub const ALL: [AppLanguage; 2] = [AppLanguage::Es, AppLanguage::En];

    pub fn code(self) -> &'static str {
        match self {
            AppLanguage::Es => "es",
            AppLanguage::En => "en",
        }
    }

    pub fn native_name(self) -> &'static str {
        match self {
            AppLanguage::Es => "Español",
            AppLanguage::En => "English",
        }
    }
}

/// Application visual theme preference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    Light,
    Dark,
    #[default]
    Auto,
}

impl ThemeMode {
    pub const ALL: [ThemeMode; 3] = [ThemeMode::Light, ThemeMode::Dark, ThemeMode::Auto];
}

/// Target guest architecture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Architecture {
    #[default]
    X86_64,
    Aarch64,
}

impl Architecture {
    pub const ALL: [Architecture; 2] = [Architecture::X86_64, Architecture::Aarch64];

    pub fn label(self) -> &'static str {
        match self {
            Architecture::X86_64 => "x86_64",
            Architecture::Aarch64 => "aarch64",
        }
    }

    pub fn qemu_binary_stem(self) -> &'static str {
        match self {
            Architecture::X86_64 => "qemu-system-x86_64",
            Architecture::Aarch64 => "qemu-system-aarch64",
        }
    }
}

/// Virtualization acceleration backend.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum AcceleratorKind {
    /// Automatically pick the best available accelerator for the current OS.
    #[default]
    Auto,
    /// Windows Hypervisor Platform.
    Whpx,
    /// Linux Kernel-based Virtual Machine.
    Kvm,
    /// macOS Hypervisor.framework.
    Hvf,
    /// Pure software emulation (Tiny Code Generator).
    Tcg,
}

impl AcceleratorKind {
    pub const ALL: [AcceleratorKind; 5] = [
        AcceleratorKind::Auto,
        AcceleratorKind::Whpx,
        AcceleratorKind::Kvm,
        AcceleratorKind::Hvf,
        AcceleratorKind::Tcg,
    ];

    pub fn qemu_flag(self) -> Option<&'static str> {
        match self {
            AcceleratorKind::Auto => None,
            AcceleratorKind::Whpx => Some("whpx"),
            AcceleratorKind::Kvm => Some("kvm"),
            AcceleratorKind::Hvf => Some("hvf"),
            AcceleratorKind::Tcg => Some("tcg"),
        }
    }

    /// Resolves `Auto` against the host's reported accelerator list, falling back to `Tcg`.
    pub fn resolve(self, available: &[AcceleratorKind]) -> AcceleratorKind {
        if self != AcceleratorKind::Auto {
            return self;
        }
        for preferred in [
            AcceleratorKind::Whpx,
            AcceleratorKind::Kvm,
            AcceleratorKind::Hvf,
        ] {
            if available.contains(&preferred) {
                return preferred;
            }
        }
        AcceleratorKind::Tcg
    }
}

/// Virtual disk image format.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum DiskFormat {
    #[default]
    Qcow2,
    Raw,
}

impl DiskFormat {
    pub const ALL: [DiskFormat; 2] = [DiskFormat::Qcow2, DiskFormat::Raw];

    pub fn as_str(self) -> &'static str {
        match self {
            DiskFormat::Qcow2 => "qcow2",
            DiskFormat::Raw => "raw",
        }
    }
}

/// Firmware type used to boot a virtual machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum FirmwareMode {
    /// Legacy SeaBIOS firmware (default for maximum compatibility).
    #[default]
    Bios,
    /// Modern UEFI firmware backed by OVMF / EDK2 pflash images.
    Uefi,
}

impl FirmwareMode {
    pub const ALL: [FirmwareMode; 2] = [FirmwareMode::Bios, FirmwareMode::Uefi];

    pub fn label(self) -> &'static str {
        match self {
            FirmwareMode::Bios => "BIOS",
            FirmwareMode::Uefi => "UEFI (OVMF)",
        }
    }
}

/// Virtual TPM 2.0 device interface exposed to the guest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TpmModel {
    /// Command Response Buffer (`tpm-crb`, recommended for TPM 2.0 & Windows 11 on x86_64).
    #[default]
    Crb,
    /// TPM Interface Specification (`tpm-tis` on x86_64, `tpm-tis-device` on aarch64).
    Tis,
}

impl TpmModel {
    pub const ALL: [TpmModel; 2] = [TpmModel::Crb, TpmModel::Tis];

    pub fn label(self) -> &'static str {
        match self {
            Self::Crb => "tpm-crb",
            Self::Tis => "tpm-tis",
        }
    }

    pub fn qemu_device(self, arch: Architecture) -> &'static str {
        match arch {
            Architecture::Aarch64 => "tpm-tis-device",
            Architecture::X86_64 => match self {
                Self::Crb => "tpm-crb",
                Self::Tis => "tpm-tis",
            },
        }
    }
}

/// Per-VM firmware security and virtual TPM 2.0 configuration persisted in `vm.toml`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub struct SecurityConfig {
    /// Enable UEFI Secure Boot (requires `FirmwareMode::Uefi`).
    #[serde(default)]
    pub secure_boot: bool,
    /// Attach an emulated TPM 2.0 device backed by `swtpm`.
    #[serde(default)]
    pub tpm_enabled: bool,
    /// Guest TPM 2.0 hardware interface model.
    #[serde(default)]
    pub tpm_model: TpmModel,
}

/// Boot device priority order passed to QEMU `-boot`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum BootOrder {
    /// Try primary disk first, then ISO/CD-ROM (`order=dc`).
    #[default]
    DiskThenIso,
    /// Try ISO/CD-ROM first, then primary disk (`order=cd`).
    IsoThenDisk,
    /// Enable interactive firmware boot menu (`order=dc,menu=on`).
    BootMenu,
}

impl BootOrder {
    pub const ALL: [BootOrder; 3] = [
        BootOrder::DiskThenIso,
        BootOrder::IsoThenDisk,
        BootOrder::BootMenu,
    ];

    pub fn qemu_arg(self) -> &'static str {
        match self {
            BootOrder::DiskThenIso => "order=dc",
            BootOrder::IsoThenDisk => "order=cd",
            BootOrder::BootMenu => "order=dc,menu=on",
        }
    }
}

/// Networking mode for a virtual machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum NetworkMode {
    /// User-mode NAT with optional host-to-guest port forwarding (`-netdev user`).
    #[default]
    UserNat,
    /// Fully isolated VM with no network interface (`-nic none`).
    Isolated,
}

impl NetworkMode {
    pub const ALL: [NetworkMode; 2] = [NetworkMode::UserNat, NetworkMode::Isolated];
}

/// Virtual NIC hardware model exposed to the guest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum NicModel {
    /// Paravirtualized high-performance VirtIO NIC (`virtio-net-pci`).
    VirtioNet,
    /// Intel Gigabit Ethernet (`e1000`, broad out-of-the-box OS support).
    #[default]
    E1000,
    /// Legacy Realtek 8139 (`rtl8139`).
    Rtl8139,
}

impl NicModel {
    pub const ALL: [NicModel; 3] = [NicModel::VirtioNet, NicModel::E1000, NicModel::Rtl8139];

    pub fn qemu_device(self) -> &'static str {
        match self {
            NicModel::VirtioNet => "virtio-net-pci",
            NicModel::E1000 => "e1000",
            NicModel::Rtl8139 => "rtl8139",
        }
    }

    pub fn label(self) -> &'static str {
        self.qemu_device()
    }
}

/// Transport protocol for a QEMU NAT `hostfwd` rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum PortProtocol {
    #[default]
    Tcp,
    Udp,
}

impl PortProtocol {
    pub const ALL: [PortProtocol; 2] = [PortProtocol::Tcp, PortProtocol::Udp];

    pub fn as_str(self) -> &'static str {
        match self {
            PortProtocol::Tcp => "tcp",
            PortProtocol::Udp => "udp",
        }
    }
}

/// Host-to-guest NAT port forwarding rule (`hostfwd=<proto>::<host_port>-:<guest_port>`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PortForwardRule {
    pub protocol: PortProtocol,
    pub host_port: u16,
    pub guest_port: u16,
    #[serde(default)]
    pub label: String,
}

impl PortForwardRule {
    pub fn validate(&self) -> CoreResult<()> {
        if self.host_port == 0 {
            return Err(CoreError::Validation(
                "Host port must be between 1 and 65535".into(),
            ));
        }
        if self.guest_port == 0 {
            return Err(CoreError::Validation(
                "Guest port must be between 1 and 65535".into(),
            ));
        }
        Ok(())
    }

    pub fn qemu_hostfwd_arg(&self) -> String {
        format!(
            "hostfwd={}::{}-:{}",
            self.protocol.as_str(),
            self.host_port,
            self.guest_port
        )
    }
}

/// Persistent network configuration stored inside `VmSpec`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NetworkConfig {
    #[serde(default)]
    pub mode: NetworkMode,
    #[serde(default)]
    pub model: NicModel,
    #[serde(default)]
    pub port_forwards: Vec<PortForwardRule>,
}

impl Default for NetworkConfig {
    fn default() -> Self {
        Self {
            mode: NetworkMode::UserNat,
            model: NicModel::E1000,
            port_forwards: Vec::new(),
        }
    }
}

impl NetworkConfig {
    pub fn validate(&self) -> CoreResult<()> {
        let mut seen_host_ports: HashSet<(PortProtocol, u16)> = HashSet::new();
        for rule in &self.port_forwards {
            rule.validate()?;
            if !seen_host_ports.insert((rule.protocol, rule.host_port)) {
                return Err(CoreError::Validation(format!(
                    "Duplicate {} host port forwarding rule for port {}",
                    rule.protocol.as_str().to_uppercase(),
                    rule.host_port
                )));
            }
        }
        Ok(())
    }
}

/// Classification of the host processor architecture for automatic QEMU compatibility presets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum HostCpuProfile {
    /// Intel 12th/13th/14th Gen or Core Ultra hybrid (P-core + E-core) CPU.
    IntelHybrid,
    /// Non-hybrid Intel x86_64 processor.
    IntelStandard,
    /// AMD Ryzen / EPYC / Threadripper x86_64 processor.
    AmdRyzen,
    /// ARM64 host processor (Apple Silicon or Linux ARM64).
    Arm64,
    /// Generic or undetected host processor.
    #[default]
    Generic,
}

impl HostCpuProfile {
    /// Classifies a host CPU from its OS brand string and architecture.
    pub fn classify(cpu_model: Option<&str>, arch: &str) -> Self {
        if arch.eq_ignore_ascii_case("aarch64") || arch.eq_ignore_ascii_case("arm64") {
            return Self::Arm64;
        }
        let Some(raw) = cpu_model else {
            return Self::Generic;
        };
        let lower = raw.to_ascii_lowercase();
        if lower.contains("apple") {
            return Self::Arm64;
        }

        const HYBRID_MARKERS: &[&str] = &[
            "12th gen",
            "13th gen",
            "14th gen",
            "core(tm) ultra",
            "core ultra",
            "alder lake",
            "raptor lake",
            "meteor lake",
            "arrow lake",
            "lunar lake",
            "i3-12",
            "i5-12",
            "i7-12",
            "i9-12",
            "i3-13",
            "i5-13",
            "i7-13",
            "i9-13",
            "i3-14",
            "i5-14",
            "i7-14",
            "i9-14",
            " n100",
            " n200",
            " n300",
            " n305",
        ];
        if HYBRID_MARKERS.iter().any(|m| lower.contains(m)) {
            return Self::IntelHybrid;
        }
        if lower.contains("intel") {
            return Self::IntelStandard;
        }
        if lower.contains("amd")
            || lower.contains("ryzen")
            || lower.contains("epyc")
            || lower.contains("threadripper")
        {
            return Self::AmdRyzen;
        }
        Self::Generic
    }

    pub fn is_hybrid(self) -> bool {
        self == Self::IntelHybrid
    }

    /// Returns the recommended x86_64 `-cpu` value for the given host CPU and accelerator.
    ///
    /// Under WHPX on Windows, disabling `tsc-deadline` avoids `WHvX64RegisterTscDeadline`
    /// (`00002095`, `hr=c0350005`) timer hangs, and stripping `hle`/`rtm`/`arat` suppresses
    /// unsupported CPUID warnings. On 12th–14th Gen / Core Ultra hybrid Intel hosts,
    /// `Westmere` avoids known WHPX boot freezes seen with Haswell/Broadwell/Skylake
    /// while retaining SSE4.2, POPCNT, and AES-NI required by Windows 11.
    pub fn recommended_x86_64_cpu(self, accel: AcceleratorKind) -> &'static str {
        match accel {
            AcceleratorKind::Whpx => match self {
                Self::IntelHybrid => "Westmere,-svm,-vmx,-tsc-deadline,-arat",
                Self::IntelStandard => "Skylake-Client,-svm,-vmx,-hle,-rtm,-tsc-deadline,-arat",
                Self::AmdRyzen => "Haswell,-svm,-vmx,-hle,-rtm,-tsc-deadline,-arat",
                Self::Arm64 => "max",
                Self::Generic => "Nehalem,-svm,-vmx,-tsc-deadline,-arat",
            },
            AcceleratorKind::Kvm | AcceleratorKind::Hvf => "host",
            AcceleratorKind::Tcg | AcceleratorKind::Auto => "max",
        }
    }

    /// Whether WHPX `kernel-irqchip=off` is recommended automatically for this host CPU.
    ///
    /// On Windows 11 and modern QEMU (10+/11+), WHPX's in-kernel Hyper-V APIC controller
    /// is required for reliable OVMF/UEFI SMP boot; forcing `kernel-irqchip=off` stalls
    /// TianoCore on multi-vCPU guests. Users on legacy Windows 10 hosts can still opt into
    /// `WhpxIrqchipMode::Off` explicitly in Advanced settings.
    pub fn recommends_whpx_irqchip_off(self) -> bool {
        false
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::IntelHybrid => "Intel Hybrid (P+E)",
            Self::IntelStandard => "Intel x86_64",
            Self::AmdRyzen => "AMD Ryzen / EPYC",
            Self::Arm64 => "ARM64",
            Self::Generic => "Generic x86_64",
        }
    }
}

/// Guest CPU model preset passed to QEMU `-cpu`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum CpuModelPreset {
    /// Automatically choose the safest compatible CPU model for the host CPU & accelerator.
    #[default]
    Auto,
    /// Intel Westmere without nested VMX/SVM (most reliable on Intel 12th–14th Gen hybrid WHPX; supports SSE4.2/POPCNT/AES-NI).
    Westmere,
    /// Intel Skylake-Client without nested VMX/SVM (modern x86_64 feature set).
    SkylakeClient,
    /// Intel Haswell without nested VMX/SVM (high compatibility on WHPX & AMD/Intel hosts).
    Haswell,
    /// Intel Nehalem without nested VMX/SVM (broad legacy compatibility).
    Nehalem,
    /// All features supported by the accelerator (`max`).
    Max,
    /// Direct host passthrough (`host`, best on KVM/HVF).
    Host,
    /// QEMU default generic x86_64 (`qemu64`).
    Qemu64,
}

impl CpuModelPreset {
    pub const ALL: [CpuModelPreset; 8] = [
        CpuModelPreset::Auto,
        CpuModelPreset::Westmere,
        CpuModelPreset::SkylakeClient,
        CpuModelPreset::Haswell,
        CpuModelPreset::Nehalem,
        CpuModelPreset::Max,
        CpuModelPreset::Host,
        CpuModelPreset::Qemu64,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Westmere => "Westmere",
            Self::SkylakeClient => "Skylake-Client",
            Self::Haswell => "Haswell",
            Self::Nehalem => "Nehalem",
            Self::Max => "max",
            Self::Host => "host",
            Self::Qemu64 => "qemu64",
        }
    }

    /// Resolves this preset to the base QEMU `-cpu` argument string for `x86_64`.
    pub fn resolve_x86_64(
        self,
        accel: AcceleratorKind,
        host_profile: HostCpuProfile,
    ) -> &'static str {
        match self {
            Self::Auto => host_profile.recommended_x86_64_cpu(accel),
            Self::Westmere => match accel {
                AcceleratorKind::Whpx => "Westmere,-svm,-vmx,-tsc-deadline,-arat",
                _ => "Westmere,-svm,-vmx",
            },
            Self::SkylakeClient => match accel {
                AcceleratorKind::Whpx => "Skylake-Client,-svm,-vmx,-hle,-rtm,-tsc-deadline,-arat",
                _ => "Skylake-Client,-svm,-vmx",
            },
            Self::Haswell => match accel {
                AcceleratorKind::Whpx => "Haswell,-svm,-vmx,-hle,-rtm,-tsc-deadline,-arat",
                _ => "Haswell,-svm,-vmx",
            },
            Self::Nehalem => match accel {
                AcceleratorKind::Whpx => "Nehalem,-svm,-vmx,-tsc-deadline,-arat",
                _ => "Nehalem,-svm,-vmx",
            },
            Self::Max => "max",
            Self::Host => "host",
            Self::Qemu64 => "qemu64",
        }
    }
}

/// Controls WHPX `kernel-irqchip` behavior on Windows hosts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum WhpxIrqchipMode {
    /// Keep WHPX in-kernel irqchip enabled by default (recommended for Windows 11 and QEMU 10+/11+).
    #[default]
    Auto,
    /// Force `-accel whpx,kernel-irqchip=off` (legacy Windows 10 / debugging fallback).
    Off,
    /// Explicitly keep QEMU's default WHPX in-kernel irqchip enabled.
    On,
}

impl WhpxIrqchipMode {
    pub const ALL: [WhpxIrqchipMode; 3] = [
        WhpxIrqchipMode::Auto,
        WhpxIrqchipMode::Off,
        WhpxIrqchipMode::On,
    ];

    pub fn should_disable_irqchip(self, host_profile: HostCpuProfile) -> bool {
        match self {
            Self::Auto => host_profile.recommends_whpx_irqchip_off(),
            Self::Off => true,
            Self::On => false,
        }
    }
}

/// Per-VM advanced QEMU execution tuning persisted in `vm.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct QemuTuningConfig {
    #[serde(default)]
    pub cpu_model: CpuModelPreset,
    #[serde(default)]
    pub whpx_irqchip: WhpxIrqchipMode,
    #[serde(default)]
    pub hyperv_enlightenments: bool,
    #[serde(default)]
    pub extra_args: Vec<String>,
}

/// Splits a raw QEMU argument string into tokens while honoring single and double quotes.
pub fn split_qemu_args(raw: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;

    for ch in raw.chars() {
        match quote {
            Some(q) if ch == q => {
                quote = None;
            }
            Some(_) => current.push(ch),
            None if ch == '"' || ch == '\'' => {
                quote = Some(ch);
            }
            None if ch.is_whitespace() => {
                if !current.is_empty() {
                    args.push(std::mem::take(&mut current));
                }
            }
            None => current.push(ch),
        }
    }
    if !current.is_empty() {
        args.push(current);
    }
    args
}

/// Persistent guest operating system profile used by compatibility and preset layers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum GuestOsProfile {
    Windows11,
    Windows10,
    LinuxModern,
    LinuxLegacy,
    Bsd,
    #[default]
    Generic,
}

/// Quick creation profile that pre-populates recommended VM hardware defaults.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VmPreset {
    LinuxDesktop,
    LinuxServer,
    Windows,
    LightLab,
}

/// Recommended hardware and firmware values computed for a `VmPreset`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VmPresetValues {
    pub cpu_cores: u16,
    pub memory_mib: u32,
    pub disk_size_gib: u32,
    pub firmware: FirmwareMode,
    pub nic_model: NicModel,
    pub guest_resolution: Resolution,
    pub hyperv_enlightenments: bool,
}

impl VmPreset {
    pub const ALL: [VmPreset; 4] = [
        VmPreset::LinuxDesktop,
        VmPreset::LinuxServer,
        VmPreset::Windows,
        VmPreset::LightLab,
    ];

    /// Maps a quick creation preset to its persistent [`GuestOsProfile`].
    pub fn guest_os_profile(self) -> GuestOsProfile {
        match self {
            VmPreset::Windows => GuestOsProfile::Windows11,
            VmPreset::LinuxDesktop | VmPreset::LinuxServer | VmPreset::LightLab => {
                GuestOsProfile::LinuxModern
            }
        }
    }

    /// Computes sensible resource defaults clamped to the host machine's capabilities.
    pub fn defaults_for_host(self, host_cpus: u16, host_ram_gib: Option<u32>) -> VmPresetValues {
        let max_cpus = host_cpus.clamp(1, 128);
        let max_ram_gib = host_ram_gib.unwrap_or(16).clamp(2, 256);

        match self {
            VmPreset::LinuxDesktop => VmPresetValues {
                cpu_cores: 4.min(max_cpus),
                memory_mib: 4.min(max_ram_gib) * 1024,
                disk_size_gib: 40,
                firmware: FirmwareMode::Uefi,
                nic_model: NicModel::VirtioNet,
                guest_resolution: Resolution::new(1920, 1080),
                hyperv_enlightenments: false,
            },
            VmPreset::LinuxServer => VmPresetValues {
                cpu_cores: 2.min(max_cpus),
                memory_mib: 2.min(max_ram_gib) * 1024,
                disk_size_gib: 24,
                firmware: FirmwareMode::Bios,
                nic_model: NicModel::VirtioNet,
                guest_resolution: Resolution::new(1280, 720),
                hyperv_enlightenments: false,
            },
            VmPreset::Windows => VmPresetValues {
                cpu_cores: 4.min(max_cpus),
                memory_mib: 8.min(max_ram_gib) * 1024,
                disk_size_gib: 64,
                firmware: FirmwareMode::Uefi,
                nic_model: NicModel::E1000,
                guest_resolution: Resolution::new(1920, 1080),
                hyperv_enlightenments: true,
            },
            VmPreset::LightLab => VmPresetValues {
                cpu_cores: 2.min(max_cpus),
                memory_mib: 2.min(max_ram_gib) * 1024,
                disk_size_gib: 16,
                firmware: FirmwareMode::Bios,
                nic_model: NicModel::E1000,
                guest_resolution: Resolution::new(1280, 720),
                hyperv_enlightenments: false,
            },
        }
    }
}

/// Discovered OVMF / EDK2 UEFI firmware image paths on the host or inside QEMU.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OvmfFirmwarePaths {
    pub code_path: PathBuf,
    pub vars_template_path: Option<PathBuf>,
}

/// Resolution used for either the desktop window or the guest display.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Resolution {
    pub width: u32,
    pub height: u32,
}

impl Resolution {
    pub const fn new(width: u32, height: u32) -> Self {
        Self { width, height }
    }

    pub fn label(self) -> String {
        format!("{} × {}", self.width, self.height)
    }

    pub fn validate(self, context: &str, min_width: u32, min_height: u32) -> CoreResult<()> {
        if self.width < min_width || self.height < min_height {
            return Err(CoreError::Validation(format!(
                "{context} must be at least {min_width}x{min_height}, got {}x{}",
                self.width, self.height
            )));
        }
        if self.width > 7680 || self.height > 4320 {
            return Err(CoreError::Validation(format!(
                "{context} exceeds maximum supported dimensions (7680x4320)"
            )));
        }
        Ok(())
    }
}

/// Curated window resolution presets for desktop startup.
pub const WINDOW_RESOLUTION_PRESETS: [Resolution; 4] = [
    Resolution::new(1120, 720),
    Resolution::new(1280, 800),
    Resolution::new(1440, 900),
    Resolution::new(1600, 960),
];

/// Curated guest display resolution presets (distinct from desktop window resolution).
pub const GUEST_RESOLUTION_PRESETS: [Resolution; 4] = [
    Resolution::new(1280, 720),
    Resolution::new(1440, 900),
    Resolution::new(1920, 1080),
    Resolution::new(2560, 1440),
];

/// Converts a human-readable VM name into a safe, portable filesystem identifier.
pub fn slugify_vm_id(name: &str) -> String {
    let mut slug = String::new();
    let mut last_was_dash = false;

    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            last_was_dash = false;
        } else if !last_was_dash && !slug.is_empty() {
            slug.push('-');
            last_was_dash = true;
        }
    }

    let trimmed = slug.trim_matches('-').to_string();
    if trimmed.is_empty() {
        "vm".to_string()
    } else {
        trimmed
    }
}

/// Lifecycle status of a managed virtual machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VmStatus {
    Stopped,
    Starting,
    Running,
    Paused,
    Error,
}

/// Live execution state of a virtual machine reported via QMP or process tracking.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VmRunState {
    Stopped,
    Running,
    Paused,
}

/// Runtime metadata for a live QEMU process started by RustQ.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VmProcessInfo {
    pub vm_id: String,
    pub pid: u32,
    pub qmp_port: Option<u16>,
}

/// Secondary virtual data disk attached to a virtual machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtraDiskSpec {
    pub path: PathBuf,
    pub format: DiskFormat,
    pub size_gib: u32,
}

/// Internal snapshot entry stored inside a `qcow2` virtual disk.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VmSnapshot {
    pub id: String,
    pub tag: String,
    pub vm_size: String,
    pub date: String,
    pub vm_clock: String,
}

/// Real virtual disk metadata returned by `qemu-img info --output=json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiskInfo {
    pub format: String,
    pub virtual_size_bytes: u64,
    pub actual_size_bytes: u64,
    pub backing_filename: Option<String>,
    pub dirty_flag: bool,
}

/// Formats a byte count into a concise human-readable binary unit string (KiB, MiB, GiB).
pub fn format_bytes_human(bytes: u64) -> String {
    const KIB: f64 = 1024.0;
    const MIB: f64 = KIB * 1024.0;
    const GIB: f64 = MIB * 1024.0;
    let b = bytes as f64;
    if b >= GIB {
        format!("{:.2} GiB", b / GIB)
    } else if b >= MIB {
        format!("{:.1} MiB", b / MIB)
    } else if b >= KIB {
        format!("{:.0} KiB", b / KIB)
    } else {
        format!("{bytes} B")
    }
}

/// User-submitted parameters for creating a new virtual machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreateVmRequest {
    pub name: String,
    pub architecture: Architecture,
    pub cpu_cores: u16,
    pub memory_mib: u32,
    pub disk_format: DiskFormat,
    pub disk_size_gib: u32,
    pub iso_path: Option<PathBuf>,
    pub accelerator: AcceleratorKind,
    pub guest_resolution: Resolution,
    pub storage_dir: PathBuf,
    pub firmware: FirmwareMode,
    pub boot_order: BootOrder,
    pub network: NetworkConfig,
    pub security: SecurityConfig,
}

impl CreateVmRequest {
    /// Validates the creation request and builds a concrete `VmSpec` with resolved disk path.
    pub fn into_spec(&self) -> CoreResult<VmSpec> {
        let trimmed_name = self.name.trim();
        if trimmed_name.is_empty() {
            return Err(CoreError::Validation("VM name cannot be empty".into()));
        }

        let id = slugify_vm_id(trimmed_name);
        let disk_filename = format!("disk.{}", self.disk_format.as_str());
        let disk_path = self.storage_dir.join(&id).join(disk_filename);

        let spec = VmSpec {
            id,
            name: trimmed_name.to_string(),
            architecture: self.architecture,
            cpu_cores: self.cpu_cores,
            memory_mib: self.memory_mib,
            disk_path,
            disk_format: self.disk_format,
            disk_size_gib: self.disk_size_gib,
            iso_path: self.iso_path.clone(),
            accelerator: self.accelerator,
            guest_resolution: self.guest_resolution,
            extra_disks: Vec::new(),
            firmware: self.firmware,
            boot_order: self.boot_order,
            network: self.network.clone(),
            qemu_tuning: QemuTuningConfig::default(),
            security: self.security,
            guest_os: GuestOsProfile::default(),
        };
        spec.validate()?;
        Ok(spec)
    }
}

/// Specification for a virtual machine persisted in `vm.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VmSpec {
    pub id: String,
    pub name: String,
    pub architecture: Architecture,
    pub cpu_cores: u16,
    pub memory_mib: u32,
    pub disk_path: PathBuf,
    pub disk_format: DiskFormat,
    pub disk_size_gib: u32,
    pub iso_path: Option<PathBuf>,
    pub accelerator: AcceleratorKind,
    pub guest_resolution: Resolution,
    #[serde(default)]
    pub extra_disks: Vec<ExtraDiskSpec>,
    #[serde(default)]
    pub firmware: FirmwareMode,
    #[serde(default)]
    pub boot_order: BootOrder,
    #[serde(default)]
    pub network: NetworkConfig,
    #[serde(default)]
    pub qemu_tuning: QemuTuningConfig,
    #[serde(default)]
    pub security: SecurityConfig,
    #[serde(default)]
    pub guest_os: GuestOsProfile,
}

impl VmSpec {
    pub fn validate(&self) -> CoreResult<()> {
        if self.id.trim().is_empty()
            || self.id.contains('/')
            || self.id.contains('\\')
            || self.id.contains("..")
        {
            return Err(CoreError::Validation(format!(
                "invalid VM id '{}'",
                self.id
            )));
        }
        if self.name.trim().is_empty() {
            return Err(CoreError::Validation("VM name cannot be empty".into()));
        }
        if self.cpu_cores == 0 || self.cpu_cores > 128 {
            return Err(CoreError::Validation(format!(
                "CPU cores must be between 1 and 128, got {}",
                self.cpu_cores
            )));
        }
        if self.memory_mib < 256 || self.memory_mib > 262_144 {
            return Err(CoreError::Validation(format!(
                "Memory must be between 256 MiB and 262144 MiB, got {}",
                self.memory_mib
            )));
        }
        if self.disk_size_gib == 0 || self.disk_size_gib > 16_384 {
            return Err(CoreError::Validation(format!(
                "Disk size must be between 1 GiB and 16384 GiB, got {}",
                self.disk_size_gib
            )));
        }
        self.guest_resolution
            .validate("guest resolution", 640, 480)?;
        for extra in &self.extra_disks {
            if extra.size_gib == 0 || extra.size_gib > 16_384 {
                return Err(CoreError::Validation(format!(
                    "Extra disk size must be between 1 GiB and 16384 GiB, got {}",
                    extra.size_gib
                )));
            }
            if extra.path.as_os_str().is_empty() {
                return Err(CoreError::Validation(
                    "Extra disk path cannot be empty".into(),
                ));
            }
        }
        if self.security.secure_boot && self.firmware != FirmwareMode::Uefi {
            return Err(CoreError::Validation(
                "Secure Boot requires UEFI (OVMF) firmware".into(),
            ));
        }
        self.network.validate()?;
        Ok(())
    }
}

/// Where a QEMU installation was discovered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QemuSource {
    Manual,
    Portable,
    WellKnownLocation,
    SystemPath,
}

/// Verified QEMU installation metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QemuInstallation {
    pub source: QemuSource,
    pub root_dir: PathBuf,
    pub system_x86_64: PathBuf,
    pub qemu_img: PathBuf,
    pub version: String,
}

/// Result of scanning all candidate locations for QEMU.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QemuDetectionReport {
    Found(QemuInstallation),
    Missing { searched_locations: Vec<PathBuf> },
}

/// Execution mode for configuration and runtime storage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StorageMode {
    Portable,
    Standard,
}

/// Concrete directories resolved by the platform layer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppDirectories {
    pub mode: StorageMode,
    pub config_dir: PathBuf,
    pub data_dir: PathBuf,
    pub machines_dir: PathBuf,
    pub runtime_dir: PathBuf,
    pub settings_file: PathBuf,
}

/// Host hardware and virtualization capabilities probed by the platform layer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostCapabilities {
    pub os_name: String,
    pub arch: String,
    pub logical_cpus: u16,
    pub total_memory_mib: Option<u64>,
    pub available_accelerators: Vec<AcceleratorKind>,
    pub cpu_model: Option<String>,
    pub cpu_profile: HostCpuProfile,
    /// Optional actionable diagnostic when a native hypervisor (e.g. `/dev/kvm`, HVF) is unavailable or lacks permissions.
    pub hypervisor_note: Option<String>,
}

impl HostCapabilities {
    /// Returns the native guest architecture matching this host CPU (`aarch64` on ARM64, otherwise `x86_64`).
    pub fn default_architecture(&self) -> Architecture {
        if self.arch.eq_ignore_ascii_case("aarch64") || self.arch.eq_ignore_ascii_case("arm64") {
            Architecture::Aarch64
        } else {
            Architecture::X86_64
        }
    }

    /// Returns detected host RAM rounded to the nearest whole GiB (minimum 1 GiB).
    pub fn total_memory_gib(&self) -> Option<u32> {
        self.total_memory_mib
            .map(|mib| ((mib + 512) / 1024).max(1).min(u32::MAX as u64) as u32)
    }

    /// Returns quick vCPU preset stops tailored to this host's logical CPU count.
    pub fn cpu_presets(&self) -> Vec<u32> {
        let max_cpu = u32::from(self.logical_cpus).clamp(1, 128);
        if max_cpu <= 4 {
            return (1..=max_cpu).collect();
        }
        let candidates: &[u32] = if max_cpu <= 16 {
            &[1, 2, 4, 6, 8, 12, 16]
        } else if max_cpu <= 32 {
            &[1, 2, 4, 8, 12, 16, 24, 32]
        } else {
            &[1, 2, 4, 8, 16, 32, 64, 96, 128]
        };
        let mut stops: Vec<u32> = candidates
            .iter()
            .copied()
            .filter(|&c| c <= max_cpu)
            .collect();
        if stops.last().copied() != Some(max_cpu) {
            stops.push(max_cpu);
        }
        stops
    }

    /// Returns quick RAM preset stops (in GiB) tailored to this host's installed memory.
    pub fn ram_presets_gib(&self) -> Vec<u32> {
        let max_gib = self.total_memory_gib().unwrap_or(32).clamp(2, 256);
        let candidates: &[u32] = if max_gib <= 8 {
            &[1, 2, 4, 6, 8]
        } else if max_gib <= 16 {
            &[1, 2, 4, 8, 12, 16]
        } else if max_gib <= 32 {
            &[1, 2, 4, 8, 16, 24, 32]
        } else if max_gib <= 64 {
            &[2, 4, 8, 16, 32, 48, 64]
        } else {
            &[4, 8, 16, 32, 64, 128, 256]
        };
        let mut stops: Vec<u32> = candidates
            .iter()
            .copied()
            .filter(|&g| g <= max_gib)
            .collect();
        if stops.last().copied() != Some(max_gib) {
            stops.push(max_gib);
        }
        stops
    }
}

/// Transparent plan describing a QEMU runtime download before execution.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimeInstallPlan {
    pub version: String,
    pub platform_id: String,
    pub source_name: String,
    pub download_url: String,
    pub sha256: String,
    pub archive_size_bytes: u64,
    pub destination_dir: PathBuf,
    pub expected_binaries: Vec<String>,
    #[serde(default)]
    pub published: bool,
}

/// Progress update emitted during a runtime download/install operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RuntimeInstallStage {
    Downloading {
        downloaded_bytes: u64,
        total_bytes: Option<u64>,
    },
    VerifyingIntegrity,
    Extracting,
    Completed(PathBuf),
}
