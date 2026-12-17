use std::path::{Path, PathBuf};
use std::sync::Arc;

use rustq_compat::{
    CompatEngine, CompatRequest, DefaultCompatEngine, FirmwarePlan, HostFactsProvider, PolicyMode,
};
use rustq_core::{
    AcceleratorKind, AppSettings, Architecture, BootOrder, DiskFormat, FirmwareMode,
    GuestOsProfile, NetworkConfig, PlatformProvider, QemuDetectionReport, QemuDetector,
    QemuTuningConfig, Resolution, SecurityConfig, TpmModel, VmSpec,
};
use rustq_platform::HostPlatform;
use rustq_qemu::{
    DefaultQemuDetector, OvmfLocator, ProcessQemuFactsProber, QemuCommandBuilder, emit_launch_plan,
};
use serde::Serialize;

#[derive(Debug)]
struct CliArgs {
    guest: GuestOsProfile,
    secure_boot: bool,
    tpm: bool,
    arch: Architecture,
    json: bool,
    shadow_diff: bool,
    qemu_override: Option<PathBuf>,
}

#[derive(Serialize)]
struct JsonOutput<'a> {
    host_facts: &'a rustq_compat::HostFacts,
    qemu_facts: &'a rustq_compat::QemuFacts,
    cold_probe_ms: u64,
    cached_probe_ms: u64,
    cached_hit: bool,
    resolution: &'a rustq_compat::CompatResolution,
    emitted_args: Vec<String>,
    shadow_legacy_args: Option<Vec<String>>,
}

fn parse_args() -> CliArgs {
    let mut guest = GuestOsProfile::Windows11;
    let mut secure_boot = false;
    let mut tpm = false;
    let mut arch = Architecture::X86_64;
    let mut json = false;
    let mut shadow_diff = false;
    let mut qemu_override = None;

    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--guest" => {
                if let Some(val) = it.next() {
                    guest = match val.to_ascii_lowercase().as_str() {
                        "win11" | "windows11" => GuestOsProfile::Windows11,
                        "win10" | "windows10" => GuestOsProfile::Windows10,
                        "linux" | "linux_modern" => GuestOsProfile::LinuxModern,
                        "linux_legacy" => GuestOsProfile::LinuxLegacy,
                        "bsd" => GuestOsProfile::Bsd,
                        _ => GuestOsProfile::Generic,
                    };
                }
            }
            "--secure-boot" => secure_boot = true,
            "--tpm" => tpm = true,
            "--arch" => {
                if let Some(val) = it.next() {
                    arch = match val.to_ascii_lowercase().as_str() {
                        "aarch64" | "arm64" => Architecture::Aarch64,
                        _ => Architecture::X86_64,
                    };
                }
            }
            "--json" => json = true,
            "--shadow-diff" => shadow_diff = true,
            "--qemu" => {
                if let Some(val) = it.next() {
                    qemu_override = Some(PathBuf::from(val));
                }
            }
            "--help" | "-h" => {
                println!(
                    "Usage: compat_probe [--guest win11|win10|linux|generic] [--secure-boot] [--tpm] [--arch x86_64|aarch64] [--json] [--shadow-diff] [--qemu <path>]"
                );
                std::process::exit(0);
            }
            _ => {}
        }
    }

    CliArgs {
        guest,
        secure_boot,
        tpm,
        arch,
        json,
        shadow_diff,
        qemu_override,
    }
}

fn main() {
    let args = parse_args();
    let platform = Arc::new(HostPlatform::initialize().expect("initialize HostPlatform"));
    let host_facts = platform.host_facts();

    let qemu_binary = if let Some(path) = args.qemu_override.clone() {
        if path.is_dir() {
            path.join(platform.executable_name(args.arch.qemu_binary_stem()))
        } else {
            path
        }
    } else {
        let detector = DefaultQemuDetector::new(platform.clone());
        let settings = AppSettings::default();
        let report = detector.detect(&settings);
        let found = match report {
            QemuDetectionReport::Found(install) => match args.arch {
                Architecture::X86_64 => Some(install.system_x86_64),
                Architecture::Aarch64 => {
                    let bin = platform.executable_name("qemu-system-aarch64");
                    let candidate = install
                        .system_x86_64
                        .parent()
                        .map(|p| p.join(&bin))
                        .unwrap_or_else(|| install.root_dir.join(&bin));
                    candidate.is_file().then_some(candidate)
                }
            },
            QemuDetectionReport::Missing { .. } => None,
        };
        match found {
            Some(path) => path,
            None => {
                eprintln!(
                    "No QEMU binary found for {:?}. Pass --qemu <path> or install QEMU / RustQ portable runtime.",
                    args.arch
                );
                std::process::exit(1);
            }
        }
    };

    let cache_dir = platform.directories().data_dir.join("cache");
    let prober = ProcessQemuFactsProber::new(
        Some(cache_dir),
        platform.well_known_qemu_dirs(),
        platform.system_path_dirs(),
        platform.executable_name("swtpm"),
    );

    let (qemu_facts, first_metrics) = prober
        .probe_with_metrics(&qemu_binary, args.arch)
        .expect("probe QEMU binary");
    let (_, second_metrics) = prober
        .probe_with_metrics(&qemu_binary, args.arch)
        .expect("re-probe QEMU binary from cache");

    let spec = VmSpec {
        id: "probe-vm".to_string(),
        name: "Compat Probe VM".to_string(),
        architecture: args.arch,
        cpu_cores: 4,
        memory_mib: 4096,
        disk_path: PathBuf::from("probe-disk.qcow2"),
        disk_format: DiskFormat::Qcow2,
        disk_size_gib: 64,
        iso_path: None,
        accelerator: AcceleratorKind::Auto,
        guest_resolution: Resolution::new(1920, 1080),
        extra_disks: Vec::new(),
        firmware: FirmwareMode::Uefi,
        boot_order: BootOrder::DiskThenIso,
        network: NetworkConfig::default(),
        qemu_tuning: QemuTuningConfig {
            hyperv_enlightenments: matches!(
                args.guest,
                GuestOsProfile::Windows11 | GuestOsProfile::Windows10
            ),
            ..QemuTuningConfig::default()
        },
        security: SecurityConfig {
            secure_boot: args.secure_boot,
            tpm_enabled: args.tpm,
            tpm_model: TpmModel::Crb,
        },
        guest_os: args.guest,
    };

    let engine = DefaultCompatEngine::new();
    let resolution = engine.resolve(&CompatRequest {
        host: &host_facts,
        qemu: &qemu_facts,
        spec: &spec,
        policy: PolicyMode::Automatic,
    });

    let tpm_sock = if matches!(
        resolution.plan.tpm,
        rustq_compat::TpmPlan::SwtpmEmulator { .. }
    ) {
        Some(Path::new("tpm2/swtpm.sock"))
    } else {
        None
    };
    let emitted_args = emit_launch_plan(&resolution.plan, None, tpm_sock);

    let shadow_legacy_args = if args.shadow_diff {
        let caps = platform.capabilities();
        let ovmf = OvmfLocator::locate_for_security(
            qemu_binary.parent(),
            spec.architecture,
            spec.security.secure_boot && resolution.plan.accelerator != AcceleratorKind::Whpx,
        );
        let ovmf_ref = ovmf
            .as_ref()
            .map(|o| (o.code_path.as_path(), o.vars_template_path.as_deref()));
        QemuCommandBuilder::build_run_args_with_options(
            &spec,
            resolution.plan.accelerator,
            caps.cpu_profile,
            None,
            ovmf_ref,
            tpm_sock,
        )
        .ok()
    } else {
        None
    };

    if args.json {
        let out = JsonOutput {
            host_facts: &host_facts,
            qemu_facts: &qemu_facts,
            cold_probe_ms: first_metrics.duration_ms,
            cached_probe_ms: second_metrics.duration_ms,
            cached_hit: second_metrics.cache_hit,
            resolution: &resolution,
            emitted_args,
            shadow_legacy_args,
        };
        println!(
            "{}",
            serde_json::to_string_pretty(&out).expect("serialize JSON output")
        );
        return;
    }

    println!("=== Section 1: HostFacts ===");
    println!("OS: {:?}", host_facts.os);
    println!("Arch: {:?}", host_facts.arch);
    println!(
        "CPU: vendor={:?}, topology={:?}, isa={:?}, logical_cpus={}, brand={:?}",
        host_facts.cpu.vendor,
        host_facts.cpu.topology,
        host_facts.cpu.isa_level,
        host_facts.cpu.logical_cpus,
        host_facts.cpu.brand_string
    );
    println!("CPU Features: {:?}", host_facts.cpu.features);
    println!(
        "Memory: total_mib={:?}, available_mib={:?}",
        host_facts.memory.total_mib, host_facts.memory.available_mib
    );
    println!("Accelerators: {:?}", host_facts.accelerators);

    println!("\n=== Section 2: QemuFacts ===");
    println!("Binary: {}", qemu_facts.fingerprint.path.display());
    println!(
        "Version: {} | Completeness: {:?}",
        qemu_facts.version, qemu_facts.completeness
    );
    println!(
        "Probe timing: first={}ms (cache_hit={}), second={}ms (cache_hit={})",
        first_metrics.duration_ms,
        first_metrics.cache_hit,
        second_metrics.duration_ms,
        second_metrics.cache_hit
    );
    println!("Accelerators: {:?}", qemu_facts.accelerators);
    println!("TPM Backends: {:?}", qemu_facts.tpm_backends);
    println!("Displays: {:?}", qemu_facts.displays);
    println!("swtpm: {:?}", qemu_facts.swtpm);
    println!("Firmwares ({}):", qemu_facts.firmwares.len());
    for fw in &qemu_facts.firmwares {
        println!(
            "  - {} [source={:?}, sb={}, smm={}, ms_keys={}, code={}]",
            fw.id,
            fw.metadata_source,
            fw.secure_boot,
            fw.requires_smm,
            fw.enrolled_ms_keys,
            fw.code_path.display()
        );
    }

    println!("\n=== Section 3: CompatResolution ===");
    println!("Readiness: {:?}", resolution.readiness);
    println!("Matched KB Rules: {:?}", resolution.trace.matched_rules);
    for axis in &resolution.trace.axes {
        println!(
            "Axis [{}]: selected={:?} rank={:?}",
            axis.axis, axis.selected, axis.selected_rank
        );
        for ru in &axis.runner_ups {
            println!("  runner-up: {} rank={:?}", ru.id, ru.rank);
        }
        for rej in &axis.rejected {
            println!("  rejected:  {} reasons={:?}", rej.id, rej.reasons);
        }
    }
    println!("Diagnostics ({}):", resolution.diagnostics.len());
    for diag in &resolution.diagnostics {
        println!(
            "  - [{}] {:?} ({:?}): {} ({})",
            diag.code, diag.severity, diag.confidence, diag.detail, diag.summary_key
        );
    }
    if !resolution.plan.auxiliary_media.is_empty() {
        println!("Auxiliary Media: {:?}", resolution.plan.auxiliary_media);
    }
    if let FirmwarePlan::CombinedBios { firmware_id, .. }
    | FirmwarePlan::SplitPflash { firmware_id, .. } = &resolution.plan.firmware
    {
        println!("Selected Firmware ID: {firmware_id}");
    }
    println!("Emitted QEMU args:\n  {}", emitted_args.join(" "));

    if let Some(legacy) = shadow_legacy_args {
        println!("\n=== Section 4: Shadow Diff (compat vs legacy QemuCommandBuilder) ===");
        if emitted_args == legacy {
            println!("Exact token-for-token parity (0 differences).");
        } else {
            let max_len = emitted_args.len().max(legacy.len());
            for i in 0..max_len {
                let a = emitted_args.get(i).map(String::as_str).unwrap_or("<none>");
                let b = legacy.get(i).map(String::as_str).unwrap_or("<none>");
                if a != b {
                    println!("  [{i}] compat: {a}");
                    println!("  [{i}] legacy: {b}");
                }
            }
        }
    }
}
