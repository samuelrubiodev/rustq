use std::collections::HashSet;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::error::{CoreError, CoreResult};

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

/// Explicit user policy for attaching the generated Windows 11 unattended assist ISO.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AssistMediaPolicy {
    /// Let `rustq-compat` decide automatically from `GuestOsProfile`, `IsoFacts`, and TPM/Secure Boot state.
    #[default]
    Auto,
    /// Force generating and attaching the Windows 11 assist ISO even on custom/unrecognized ISOs or profiles.
    ForceEnable,
    /// Never attach the generated Windows 11 assist ISO, even if TPM/Secure Boot are degraded.
    Disable,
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
    /// Policy for the generated Windows 11 unattended bypass ISO (`autounattend.xml`).
    #[serde(default)]
    pub win11_assist: AssistMediaPolicy,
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

/// Discovered OVMF / EDK2 UEFI firmware image paths on the host or inside QEMU.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OvmfFirmwarePaths {
    pub code_path: PathBuf,
    pub vars_template_path: Option<PathBuf>,
}
