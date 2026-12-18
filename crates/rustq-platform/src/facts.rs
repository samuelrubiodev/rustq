use rustq_compat::facts::{AcceleratorAvailability, AcceleratorProbe};
use rustq_compat::{
    CpuFeatureBits, CpuTopology, CpuVendor, HostCpuFacts, HostFacts, HostMemoryFacts, HostOsInfo,
    IsaLevel,
};
use rustq_core::{AcceleratorKind, Architecture};

use crate::os;

/// Probes real host facts in 100% safe Rust, caching expensive OS queries at the caller.
pub fn probe_host_facts() -> HostFacts {
    let arch = detect_host_arch();
    let logical_cpus = std::thread::available_parallelism()
        .map(|n| n.get().min(u16::MAX as usize) as u16)
        .unwrap_or(4);

    let (isa_level, features) = detect_runtime_isa_and_features();
    let brand_string = os::host_cpu_model();
    let vendor = detect_cpu_vendor(brand_string.as_deref(), arch);

    #[cfg(target_os = "windows")]
    let (os_info, topology, memory, accelerators) =
        probe_windows_facts(logical_cpus, brand_string.as_deref());

    #[cfg(target_os = "linux")]
    let (os_info, topology, memory, accelerators) =
        probe_linux_facts(logical_cpus, brand_string.as_deref());

    #[cfg(target_os = "macos")]
    let (os_info, topology, memory, accelerators) =
        probe_macos_facts(logical_cpus, brand_string.as_deref());

    #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
    let (os_info, topology, memory, accelerators) = (
        HostOsInfo::Other {
            name: std::env::consts::OS.to_string(),
        },
        CpuTopology::Uniform {
            logical_cpus,
            physical_cores: None,
        },
        HostMemoryFacts {
            total_mib: os::total_memory_mib(),
            available_mib: None,
        },
        vec![AcceleratorProbe {
            kind: AcceleratorKind::Tcg,
            availability: AcceleratorAvailability::Available,
        }],
    );

    HostFacts {
        os: os_info,
        arch,
        cpu: HostCpuFacts {
            vendor,
            topology,
            isa_level,
            features,
            logical_cpus,
            brand_string,
        },
        memory,
        accelerators,
    }
}

fn detect_host_arch() -> Architecture {
    match std::env::consts::ARCH {
        "aarch64" => Architecture::Aarch64,
        _ => Architecture::X86_64,
    }
}

fn detect_cpu_vendor(brand: Option<&str>, arch: Architecture) -> CpuVendor {
    if let Some(raw) = brand {
        let lower = raw.to_ascii_lowercase();
        if lower.contains("intel") {
            return CpuVendor::Intel;
        }
        if lower.contains("amd") || lower.contains("ryzen") || lower.contains("epyc") {
            return CpuVendor::Amd;
        }
        if lower.contains("apple") {
            return CpuVendor::Apple;
        }
        if lower.contains("arm") || lower.contains("qualcomm") || lower.contains("snapdragon") {
            return CpuVendor::Arm;
        }
    }
    match arch {
        Architecture::Aarch64 => CpuVendor::Arm,
        Architecture::X86_64 => CpuVendor::Unknown,
    }
}

/// Safe detection of LAHF/SAHF in 64-bit mode (`lahf_lm` in CPUID leaf 0x80000001).
///
/// Rust's `std::arch::is_x86_feature_detected!` does not expose `"lahfsahf"` and
/// `#![forbid(unsafe_code)]` forbids raw `cpuid`. On Linux we inspect `/proc/cpuinfo`
/// directly for the `lahf_lm` flag; on Windows/macOS x86_64 hosts (where 64-bit OSes
/// require LAHF/SAHF alongside `cmpxchg16b`), we fall back to `cmpxchg16b && sse42`.
#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
fn detect_lahf_sahf_safe(cmpxchg16b: bool, sse42: bool) -> bool {
    #[cfg(target_os = "linux")]
    {
        if let Ok(cpuinfo) = std::fs::read_to_string("/proc/cpuinfo") {
            for line in cpuinfo.lines() {
                if let Some(rest) = line.strip_prefix("flags")
                    && let Some((_, flags)) = rest.split_once(':')
                {
                    return flags.split_whitespace().any(|f| f == "lahf_lm");
                }
            }
        }
    }
    cmpxchg16b && sse42
}

/// Safe runtime ISA level and feature detection using standard library macros (100% safe Rust).
fn detect_runtime_isa_and_features() -> (IsaLevel, CpuFeatureBits) {
    #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
    {
        let mut bits = CpuFeatureBits::EMPTY;
        let sse3 = std::arch::is_x86_feature_detected!("sse3");
        let ssse3 = std::arch::is_x86_feature_detected!("ssse3");
        let sse41 = std::arch::is_x86_feature_detected!("sse4.1");
        let sse42 = std::arch::is_x86_feature_detected!("sse4.2");
        let popcnt = std::arch::is_x86_feature_detected!("popcnt");
        let cmpxchg16b = std::arch::is_x86_feature_detected!("cmpxchg16b");
        let lahfsahf = detect_lahf_sahf_safe(cmpxchg16b, sse42);
        let aes = std::arch::is_x86_feature_detected!("aes");
        let avx = std::arch::is_x86_feature_detected!("avx");
        let avx2 = std::arch::is_x86_feature_detected!("avx2");
        let bmi1 = std::arch::is_x86_feature_detected!("bmi1");
        let bmi2 = std::arch::is_x86_feature_detected!("bmi2");
        let f16c = std::arch::is_x86_feature_detected!("f16c");
        let fma = std::arch::is_x86_feature_detected!("fma");
        let lzcnt = std::arch::is_x86_feature_detected!("lzcnt");
        let movbe = std::arch::is_x86_feature_detected!("movbe");
        let xsave = std::arch::is_x86_feature_detected!("xsave");
        let avx512f = std::arch::is_x86_feature_detected!("avx512f");
        let avx512bw = std::arch::is_x86_feature_detected!("avx512bw");
        let avx512cd = std::arch::is_x86_feature_detected!("avx512cd");
        let avx512dq = std::arch::is_x86_feature_detected!("avx512dq");
        let avx512vl = std::arch::is_x86_feature_detected!("avx512vl");

        if sse3 {
            bits.insert(CpuFeatureBits::SSE3);
        }
        if ssse3 {
            bits.insert(CpuFeatureBits::SSSE3);
        }
        if sse41 {
            bits.insert(CpuFeatureBits::SSE4_1);
        }
        if sse42 {
            bits.insert(CpuFeatureBits::SSE4_2);
        }
        if popcnt {
            bits.insert(CpuFeatureBits::POPCNT);
        }
        if cmpxchg16b {
            bits.insert(CpuFeatureBits::CMPXCHG16B);
        }
        if lahfsahf {
            bits.insert(CpuFeatureBits::LAHF_SAHF);
        }
        if aes {
            bits.insert(CpuFeatureBits::AES);
        }
        if avx {
            bits.insert(CpuFeatureBits::AVX);
        }
        if avx2 {
            bits.insert(CpuFeatureBits::AVX2);
        }
        if bmi1 {
            bits.insert(CpuFeatureBits::BMI1);
        }
        if bmi2 {
            bits.insert(CpuFeatureBits::BMI2);
        }
        if f16c {
            bits.insert(CpuFeatureBits::F16C);
        }
        if fma {
            bits.insert(CpuFeatureBits::FMA);
        }
        if lzcnt {
            bits.insert(CpuFeatureBits::LZCNT);
        }
        if movbe {
            bits.insert(CpuFeatureBits::MOVBE);
        }
        if xsave {
            bits.insert(CpuFeatureBits::XSAVE);
        }
        if avx512f {
            bits.insert(CpuFeatureBits::AVX512F);
        }
        if avx512bw {
            bits.insert(CpuFeatureBits::AVX512BW);
        }
        if avx512cd {
            bits.insert(CpuFeatureBits::AVX512CD);
        }
        if avx512dq {
            bits.insert(CpuFeatureBits::AVX512DQ);
        }
        if avx512vl {
            bits.insert(CpuFeatureBits::AVX512VL);
        }

        let v2 = cmpxchg16b && lahfsahf && sse3 && ssse3 && sse41 && sse42 && popcnt;
        let v3 = v2 && avx && avx2 && bmi1 && bmi2 && f16c && fma && lzcnt && movbe && xsave;
        let v4 = v3 && avx512f && avx512bw && avx512cd && avx512dq && avx512vl;

        let isa = if v4 {
            IsaLevel::X86V4
        } else if v3 {
            IsaLevel::X86V3
        } else if v2 {
            IsaLevel::X86V2
        } else {
            IsaLevel::X86V1
        };

        (isa, bits)
    }

    #[cfg(target_arch = "aarch64")]
    {
        let mut bits = CpuFeatureBits::EMPTY;
        if std::arch::is_aarch64_feature_detected!("aes") {
            bits.insert(CpuFeatureBits::AES);
        }
        (IsaLevel::Arm64V8, bits)
    }

    #[cfg(not(any(target_arch = "x86", target_arch = "x86_64", target_arch = "aarch64")))]
    {
        (IsaLevel::X86V1, CpuFeatureBits::EMPTY)
    }
}

#[cfg(target_os = "linux")]
use rustq_compat::{KvmAccessState, SemVer};

#[cfg(target_os = "linux")]
fn probe_linux_facts(
    logical_cpus: u16,
    _brand: Option<&str>,
) -> (
    HostOsInfo,
    CpuTopology,
    HostMemoryFacts,
    Vec<AcceleratorProbe>,
) {
    use std::fs;
    use std::path::Path;

    let kernel = fs::read_to_string("/proc/sys/kernel/osrelease")
        .ok()
        .and_then(|s| SemVer::parse(s.trim()));

    let kvm_path = Path::new("/dev/kvm");
    let kvm_access = if !kvm_path.exists() {
        KvmAccessState::DeviceMissing
    } else {
        match fs::OpenOptions::new().read(true).write(true).open(kvm_path) {
            Ok(_) => KvmAccessState::Accessible,
            Err(err) if err.kind() == std::io::ErrorKind::PermissionDenied => {
                KvmAccessState::PermissionDenied
            }
            Err(_) => KvmAccessState::Unknown,
        }
    };

    let p_core_dir = Path::new("/sys/devices/cpu_core");
    let e_core_dir = Path::new("/sys/devices/cpu_atom");
    let topology = if p_core_dir.exists() && e_core_dir.exists() {
        let p_cores = count_cpulist(&p_core_dir.join("cpus"));
        let e_cores = count_cpulist(&e_core_dir.join("cpus"));
        CpuTopology::Hybrid {
            logical_cpus,
            p_cores,
            e_cores,
        }
    } else {
        CpuTopology::Uniform {
            logical_cpus,
            physical_cores: None,
        }
    };

    let (total_mib, available_mib) = read_linux_meminfo();
    let memory = HostMemoryFacts {
        total_mib: total_mib.or_else(os::total_memory_mib),
        available_mib,
    };

    let kvm_probe = match kvm_access {
        KvmAccessState::Accessible => AcceleratorProbe {
            kind: AcceleratorKind::Kvm,
            availability: AcceleratorAvailability::Available,
        },
        KvmAccessState::PermissionDenied => AcceleratorProbe {
            kind: AcceleratorKind::Kvm,
            availability: AcceleratorAvailability::PermissionDenied {
                reason: "permission denied opening /dev/kvm".to_string(),
            },
        },
        KvmAccessState::DeviceMissing => AcceleratorProbe {
            kind: AcceleratorKind::Kvm,
            availability: AcceleratorAvailability::Unavailable {
                reason: "/dev/kvm not found".to_string(),
            },
        },
        KvmAccessState::Unknown => AcceleratorProbe {
            kind: AcceleratorKind::Kvm,
            availability: AcceleratorAvailability::Unknown {
                reason: "unable to verify /dev/kvm access".to_string(),
            },
        },
    };

    let accelerators = vec![
        kvm_probe,
        AcceleratorProbe {
            kind: AcceleratorKind::Tcg,
            availability: AcceleratorAvailability::Available,
        },
    ];

    (
        HostOsInfo::Linux { kernel, kvm_access },
        topology,
        memory,
        accelerators,
    )
}

#[cfg(target_os = "linux")]
fn count_cpulist(path: &std::path::Path) -> Option<u16> {
    let raw = std::fs::read_to_string(path).ok()?;
    let mut count: u32 = 0;
    for part in raw.trim().split(',') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        if let Some((start, end)) = part.split_once('-') {
            let s: u32 = start.parse().ok()?;
            let e: u32 = end.parse().ok()?;
            if e >= s {
                count += e - s + 1;
            }
        } else if part.parse::<u32>().is_ok() {
            count += 1;
        }
    }
    if count > 0 {
        Some(count.min(u16::MAX as u32) as u16)
    } else {
        None
    }
}

#[cfg(target_os = "linux")]
fn read_linux_meminfo() -> (Option<u64>, Option<u64>) {
    let Ok(content) = std::fs::read_to_string("/proc/meminfo") else {
        return (None, None);
    };
    let mut total_kib = None;
    let mut avail_kib = None;
    for line in content.lines() {
        if let Some(rest) = line.strip_prefix("MemTotal:") {
            total_kib = rest
                .split_whitespace()
                .next()
                .and_then(|n| n.parse::<u64>().ok());
        } else if let Some(rest) = line.strip_prefix("MemAvailable:") {
            avail_kib = rest
                .split_whitespace()
                .next()
                .and_then(|n| n.parse::<u64>().ok());
        }
    }
    (total_kib.map(|k| k / 1024), avail_kib.map(|k| k / 1024))
}

#[cfg(target_os = "macos")]
use rustq_compat::{SemVer, TriState};

#[cfg(target_os = "macos")]
fn probe_macos_facts(
    logical_cpus: u16,
    _brand: Option<&str>,
) -> (
    HostOsInfo,
    CpuTopology,
    HostMemoryFacts,
    Vec<AcceleratorProbe>,
) {
    use std::process::Command;

    let version = Command::new("sw_vers")
        .arg("-productVersion")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| SemVer::parse(String::from_utf8_lossy(&o.stdout).trim()));

    let hvf_val = sysctl_u32("kern.hv_support");
    let hvf_supported = match hvf_val {
        Some(1) => TriState::Yes,
        Some(0) => TriState::No,
        _ => TriState::Unknown,
    };

    let p_cores = sysctl_u32("hw.perflevel0.physicalcpu").map(|v| v as u16);
    let e_cores = sysctl_u32("hw.perflevel1.physicalcpu").map(|v| v as u16);
    let topology = match (p_cores, e_cores) {
        (Some(p), Some(e)) if p > 0 && e > 0 => CpuTopology::Hybrid {
            logical_cpus,
            p_cores: Some(p),
            e_cores: Some(e),
        },
        _ => CpuTopology::Uniform {
            logical_cpus,
            physical_cores: sysctl_u32("hw.physicalcpu").map(|v| v as u16),
        },
    };

    let memory = HostMemoryFacts {
        total_mib: os::total_memory_mib(),
        available_mib: None,
    };

    let hvf_probe = match hvf_supported {
        TriState::Yes => AcceleratorProbe {
            kind: AcceleratorKind::Hvf,
            availability: AcceleratorAvailability::Available,
        },
        TriState::No => AcceleratorProbe {
            kind: AcceleratorKind::Hvf,
            availability: AcceleratorAvailability::Unavailable {
                reason: "kern.hv_support=0".to_string(),
            },
        },
        TriState::Unknown => AcceleratorProbe {
            kind: AcceleratorKind::Hvf,
            availability: AcceleratorAvailability::Unknown {
                reason: "unable to verify kern.hv_support via sysctl".to_string(),
            },
        },
    };

    (
        HostOsInfo::MacOs {
            version,
            hvf_supported,
        },
        topology,
        memory,
        vec![
            hvf_probe,
            AcceleratorProbe {
                kind: AcceleratorKind::Tcg,
                availability: AcceleratorAvailability::Available,
            },
        ],
    )
}

#[cfg(target_os = "macos")]
fn sysctl_u32(key: &str) -> Option<u32> {
    let out = std::process::Command::new("sysctl")
        .args(["-n", key])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    String::from_utf8_lossy(&out.stdout).trim().parse().ok()
}

#[cfg(target_os = "windows")]
use rustq_compat::TriState;

#[cfg(target_os = "windows")]
fn probe_windows_facts(
    logical_cpus: u16,
    brand: Option<&str>,
) -> (
    HostOsInfo,
    CpuTopology,
    HostMemoryFacts,
    Vec<AcceleratorProbe>,
) {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    // Single lightweight PowerShell call to gather build, free/total RAM, physical cores, and WHPX state
    // using Win32_OptionalFeature (works without Administrator elevation).
    let ps_script = "$os=Get-CimInstance Win32_OperatingSystem; \
        $cpu=Get-CimInstance Win32_Processor | Select-Object -First 1; \
        $whpx=Get-CimInstance -ClassName Win32_OptionalFeature -Filter \"Name='HypervisorPlatform'\" -ErrorAction SilentlyContinue; \
        Write-Output \"BUILD=$($os.BuildNumber)\"; \
        Write-Output \"TOTAL_KB=$($os.TotalVisibleMemorySize)\"; \
        Write-Output \"FREE_KB=$($os.FreePhysicalMemory)\"; \
        Write-Output \"CORES=$($cpu.NumberOfCores)\"; \
        Write-Output \"LOGICAL=$($cpu.NumberOfLogicalProcessors)\"; \
        Write-Output \"WHPX=$($whpx.InstallState)\"";

    let mut build: Option<u32> = None;
    let mut total_mib: Option<u64> = None;
    let mut available_mib: Option<u64> = None;
    let mut physical_cores: Option<u16> = None;
    let mut whpx_enabled = TriState::Unknown;

    if let Ok(output) = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", ps_script])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        && output.status.success()
    {
        let stdout = String::from_utf8_lossy(&output.stdout);
        for line in stdout.lines() {
            if let Some(v) = line.strip_prefix("BUILD=") {
                build = v.trim().parse().ok();
            } else if let Some(v) = line.strip_prefix("TOTAL_KB=") {
                if let Ok(kb) = v.trim().parse::<u64>() {
                    total_mib = Some(kb / 1024);
                }
            } else if let Some(v) = line.strip_prefix("FREE_KB=") {
                if let Ok(kb) = v.trim().parse::<u64>() {
                    available_mib = Some(kb / 1024);
                }
            } else if let Some(v) = line.strip_prefix("CORES=") {
                physical_cores = v.trim().parse().ok();
            } else if let Some(v) = line.strip_prefix("WHPX=") {
                let s = v.trim().to_ascii_lowercase();
                if s == "1" || s == "enabled" {
                    whpx_enabled = TriState::Yes;
                } else if s == "2" || s == "disabled" {
                    whpx_enabled = TriState::No;
                }
            }
        }
    }

    // Detect hybrid P+E topology safely from asymmetric core/thread ratio (SMT on P-cores only)
    // or known Intel 12th+ Gen / Core Ultra asymmetric counts.
    let topology = match physical_cores {
        Some(phys) if phys > 0 && logical_cpus > phys && logical_cpus < phys.saturating_mul(2) => {
            let p_cores = logical_cpus - phys;
            let e_cores = phys.saturating_sub(p_cores);
            CpuTopology::Hybrid {
                logical_cpus,
                p_cores: Some(p_cores),
                e_cores: Some(e_cores),
            }
        }
        other => {
            let is_hybrid_brand = brand.is_some_and(|b| {
                let l = b.to_ascii_lowercase();
                l.contains("12th gen")
                    || l.contains("13th gen")
                    || l.contains("14th gen")
                    || l.contains("core(tm) ultra")
                    || l.contains("core ultra")
            });
            if is_hybrid_brand {
                CpuTopology::Hybrid {
                    logical_cpus,
                    p_cores: None,
                    e_cores: None,
                }
            } else {
                CpuTopology::Uniform {
                    logical_cpus,
                    physical_cores: other,
                }
            }
        }
    };

    let whpx_probe = match whpx_enabled {
        TriState::Yes => AcceleratorProbe {
            kind: AcceleratorKind::Whpx,
            availability: AcceleratorAvailability::Available,
        },
        TriState::No => AcceleratorProbe {
            kind: AcceleratorKind::Whpx,
            availability: AcceleratorAvailability::Unavailable {
                reason: "Windows Hypervisor Platform feature is disabled".to_string(),
            },
        },
        TriState::Unknown => AcceleratorProbe {
            kind: AcceleratorKind::Whpx,
            availability: AcceleratorAvailability::Unknown {
                reason: "unable to verify Windows Hypervisor Platform feature state".to_string(),
            },
        },
    };

    (
        HostOsInfo::Windows {
            build,
            whpx_enabled,
        },
        topology,
        HostMemoryFacts {
            total_mib: total_mib.or_else(os::total_memory_mib),
            available_mib,
        },
        vec![
            whpx_probe,
            AcceleratorProbe {
                kind: AcceleratorKind::Tcg,
                availability: AcceleratorAvailability::Available,
            },
        ],
    )
}
