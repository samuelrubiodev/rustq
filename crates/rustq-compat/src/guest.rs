use rustq_core::{FirmwareMode, GuestOsProfile, NicModel};
use serde::{Deserialize, Serialize};

use crate::facts::IsaLevel;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FirmwarePolicy {
    Required(FirmwareMode),
    Preferred(FirmwareMode),
    Any,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SecurityRequirement {
    RequiredOrAssistedBypass,
    Optional,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RtcBase {
    Localtime,
    Utc,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GuestRequirements {
    pub profile: GuestOsProfile,
    pub min_x86_isa: IsaLevel,
    pub firmware_policy: FirmwarePolicy,
    pub secure_boot: SecurityRequirement,
    pub tpm2: SecurityRequirement,
    pub wants_hyperv: bool,
    pub rtc_base: RtcBase,
    pub min_ram_mib: u32,
    pub min_vcpus: u16,
    pub preferred_nic_order: [NicModel; 3],
}

impl GuestRequirements {
    pub const fn for_profile(profile: GuestOsProfile) -> Self {
        match profile {
            GuestOsProfile::Windows11 => Self {
                profile,
                min_x86_isa: IsaLevel::X86V2,
                firmware_policy: FirmwarePolicy::Required(FirmwareMode::Uefi),
                secure_boot: SecurityRequirement::RequiredOrAssistedBypass,
                tpm2: SecurityRequirement::RequiredOrAssistedBypass,
                wants_hyperv: true,
                rtc_base: RtcBase::Localtime,
                min_ram_mib: 4096,
                min_vcpus: 2,
                preferred_nic_order: [NicModel::VirtioNet, NicModel::E1000, NicModel::Rtl8139],
            },
            GuestOsProfile::Windows10 => Self {
                profile,
                min_x86_isa: IsaLevel::X86V1,
                firmware_policy: FirmwarePolicy::Preferred(FirmwareMode::Uefi),
                secure_boot: SecurityRequirement::Optional,
                tpm2: SecurityRequirement::Optional,
                wants_hyperv: true,
                rtc_base: RtcBase::Localtime,
                min_ram_mib: 2048,
                min_vcpus: 2,
                preferred_nic_order: [NicModel::VirtioNet, NicModel::E1000, NicModel::Rtl8139],
            },
            GuestOsProfile::LinuxModern => Self {
                profile,
                min_x86_isa: IsaLevel::X86V1,
                firmware_policy: FirmwarePolicy::Preferred(FirmwareMode::Uefi),
                secure_boot: SecurityRequirement::Optional,
                tpm2: SecurityRequirement::Optional,
                wants_hyperv: false,
                rtc_base: RtcBase::Utc,
                min_ram_mib: 1024,
                min_vcpus: 1,
                preferred_nic_order: [NicModel::VirtioNet, NicModel::E1000, NicModel::Rtl8139],
            },
            GuestOsProfile::LinuxLegacy | GuestOsProfile::Bsd | GuestOsProfile::Generic => Self {
                profile,
                min_x86_isa: IsaLevel::X86V1,
                firmware_policy: FirmwarePolicy::Any,
                secure_boot: SecurityRequirement::Optional,
                tpm2: SecurityRequirement::Optional,
                wants_hyperv: false,
                rtc_base: RtcBase::Utc,
                min_ram_mib: 512,
                min_vcpus: 1,
                preferred_nic_order: [NicModel::E1000, NicModel::VirtioNet, NicModel::Rtl8139],
            },
        }
    }
}
