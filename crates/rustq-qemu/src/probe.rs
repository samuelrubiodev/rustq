use std::collections::BTreeSet;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, UNIX_EPOCH};

use rustq_compat::{
    AccelBits, BinaryFingerprint, DeviceBits, DisplayBits, ProbeCompleteness, QemuFacts,
    QemuFactsProber, SemVer, SwtpmFacts, TpmBackendBits,
};
use rustq_core::{Architecture, CoreError, CoreResult, QemuInstallation};
use serde::{Deserialize, Serialize};
use tracing::warn;

use crate::firmware_meta::discover_firmwares;
use crate::tpm::SwtpmLocator;
use crate::version::parse_qemu_version;

const PROBE_TIMEOUT: Duration = Duration::from_secs(3);
const CACHE_SCHEMA_VERSION: u32 = 2;
pub const CACHE_FILE_NAME: &str = "qemu-probe-cache.toml";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProbeMetrics {
    pub cache_hit: bool,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ProbeCacheFile {
    cache_schema_version: u32,
    #[serde(default)]
    entries: Vec<QemuFacts>,
}

/// Real `QemuFactsProber` backed by parallel bounded subprocess probes and an atomic fingerprint cache.
#[derive(Debug, Clone)]
pub struct ProcessQemuFactsProber {
    cache_path: Option<PathBuf>,
    well_known_dirs: Vec<PathBuf>,
    path_dirs: Vec<PathBuf>,
    swtpm_executable_name: String,
}

impl ProcessQemuFactsProber {
    pub fn new(
        cache_dir: Option<PathBuf>,
        well_known_dirs: Vec<PathBuf>,
        path_dirs: Vec<PathBuf>,
        swtpm_executable_name: String,
    ) -> Self {
        let cache_path = cache_dir.map(|d| d.join(CACHE_FILE_NAME));
        Self {
            cache_path,
            well_known_dirs,
            path_dirs,
            swtpm_executable_name,
        }
    }

    pub fn probe_with_metrics(
        &self,
        qemu_binary: &Path,
        target_arch: Architecture,
    ) -> CoreResult<(QemuFacts, ProbeMetrics)> {
        let start = Instant::now();
        let fingerprint = compute_fingerprint(qemu_binary)?;

        if let Some(cached) = self.load_cached(&fingerprint, target_arch) {
            return Ok((
                cached,
                ProbeMetrics {
                    cache_hit: true,
                    duration_ms: start.elapsed().as_millis() as u64,
                },
            ));
        }

        let facts = self.probe_uncached(qemu_binary, target_arch, fingerprint)?;
        self.save_cached(&facts);

        Ok((
            facts,
            ProbeMetrics {
                cache_hit: false,
                duration_ms: start.elapsed().as_millis() as u64,
            },
        ))
    }

    fn probe_uncached(
        &self,
        qemu_binary: &Path,
        target_arch: Architecture,
        fingerprint: BinaryFingerprint,
    ) -> CoreResult<QemuFacts> {
        let (ver_out, accel_out, mach_out, cpu_out, dev_out, tpm_out, disp_out, chardev_out) =
            std::thread::scope(|s| {
                let h_ver = s.spawn(|| run_probe_cmd(qemu_binary, &["--version"]));
                let h_accel = s.spawn(|| run_probe_cmd(qemu_binary, &["-accel", "help"]));
                let h_mach = s.spawn(|| run_probe_cmd(qemu_binary, &["-machine", "help"]));
                let h_cpu = s.spawn(|| run_probe_cmd(qemu_binary, &["-cpu", "help"]));
                let h_dev = s.spawn(|| run_probe_cmd(qemu_binary, &["-device", "help"]));
                let h_tpm = s.spawn(|| run_probe_cmd(qemu_binary, &["-tpmdev", "help"]));
                let h_disp = s.spawn(|| run_probe_cmd(qemu_binary, &["-display", "help"]));
                let h_chardev = s.spawn(|| run_probe_cmd(qemu_binary, &["-chardev", "help"]));

                (
                    h_ver.join().ok().flatten(),
                    h_accel.join().ok().flatten(),
                    h_mach.join().ok().flatten(),
                    h_cpu.join().ok().flatten(),
                    h_dev.join().ok().flatten(),
                    h_tpm.join().ok().flatten(),
                    h_disp.join().ok().flatten(),
                    h_chardev.join().ok().flatten(),
                )
            });

        let mut failed_probes = Vec::new();

        let version = match ver_out {
            Some(ref o) if o.success => parse_qemu_version(&o.stdout)
                .and_then(|v| SemVer::parse(&v))
                .unwrap_or_default(),
            _ => {
                failed_probes.push("--version".to_string());
                SemVer::default()
            }
        };

        let accelerators = match accel_out {
            Some(ref o) if o.success => parse_accelerators(&o.stdout, &o.stderr, o.success),
            _ => {
                failed_probes.push("-accel help".to_string());
                AccelBits::EMPTY
            }
        };

        let machines = match mach_out {
            Some(ref o) if o.success => parse_machines(&o.stdout, &o.stderr, o.success),
            _ => {
                failed_probes.push("-machine help".to_string());
                BTreeSet::new()
            }
        };

        let cpu_models = match cpu_out {
            Some(ref o) if o.success => parse_cpu_models(&o.stdout, &o.stderr, o.success),
            _ => {
                failed_probes.push("-cpu help".to_string());
                BTreeSet::new()
            }
        };

        let devices = match dev_out {
            Some(ref o) if o.success => parse_devices(&o.stdout, &o.stderr, o.success),
            _ => {
                failed_probes.push("-device help".to_string());
                DeviceBits::EMPTY
            }
        };

        let tpm_backends = match tpm_out {
            Some(ref o) => {
                let (bits, probe_ok) = parse_tpm_backends(&o.stdout, &o.stderr, o.success);
                if !probe_ok {
                    failed_probes.push("-tpmdev help".to_string());
                }
                bits
            }
            None => {
                failed_probes.push("-tpmdev help".to_string());
                TpmBackendBits::EMPTY
            }
        };

        let displays = match disp_out {
            Some(ref o) if o.success => parse_displays(&o.stdout, &o.stderr, o.success),
            _ => {
                failed_probes.push("-display help".to_string());
                DisplayBits::EMPTY
            }
        };

        // Best-effort probe: failing `-chardev help` never degrades probe completeness.
        let has_chardev_qemu_vdagent = chardev_out
            .as_ref()
            .is_some_and(|o| parse_chardev_qemu_vdagent(&o.stdout, &o.stderr, o.success));

        let completeness = if failed_probes.is_empty() {
            ProbeCompleteness::Complete
        } else if failed_probes.len() >= 6 {
            ProbeCompleteness::FallbackOnly
        } else {
            ProbeCompleteness::Partial { failed_probes }
        };

        let qemu_root = qemu_binary.parent();
        let firmwares = discover_firmwares(qemu_root, target_arch);

        let swtpm = SwtpmLocator::locate(
            qemu_root,
            &self.well_known_dirs,
            &self.path_dirs,
            &self.swtpm_executable_name,
        )
        .map(|binary_path| {
            let swtpm_ver = run_probe_cmd(&binary_path, &["--version"])
                .filter(|o| o.success)
                .and_then(|o| parse_swtpm_version(&o.stdout));
            SwtpmFacts {
                binary_path,
                version: swtpm_ver,
            }
        });

        Ok(QemuFacts {
            fingerprint,
            version,
            target_arch,
            completeness,
            accelerators,
            machines,
            cpu_models,
            devices,
            tpm_backends,
            displays,
            firmwares,
            swtpm,
            has_chardev_qemu_vdagent,
        })
    }

    fn load_cached(
        &self,
        fingerprint: &BinaryFingerprint,
        target_arch: Architecture,
    ) -> Option<QemuFacts> {
        let path = self.cache_path.as_ref()?;
        let raw = fs::read_to_string(path).ok()?;
        let cache: ProbeCacheFile = match toml::from_str(&raw) {
            Ok(c) => c,
            Err(err) => {
                warn!(
                    "ignoring corrupt QEMU probe cache '{}': {err}",
                    path.display()
                );
                return None;
            }
        };
        if cache.cache_schema_version != CACHE_SCHEMA_VERSION {
            return None;
        }
        cache
            .entries
            .into_iter()
            .find(|e| e.fingerprint == *fingerprint && e.target_arch == target_arch)
    }

    fn save_cached(&self, facts: &QemuFacts) {
        let Some(path) = self.cache_path.as_ref() else {
            return;
        };
        if let Some(parent) = path.parent()
            && let Err(err) = fs::create_dir_all(parent)
        {
            warn!(
                "failed to create probe cache dir '{}': {err}",
                parent.display()
            );
            return;
        }

        let mut entries = fs::read_to_string(path)
            .ok()
            .and_then(|raw| toml::from_str::<ProbeCacheFile>(&raw).ok())
            .filter(|c| c.cache_schema_version == CACHE_SCHEMA_VERSION)
            .map(|c| c.entries)
            .unwrap_or_default();

        entries.retain(|e| {
            !(e.fingerprint.path == facts.fingerprint.path && e.target_arch == facts.target_arch)
        });
        entries.push(facts.clone());

        let payload = ProbeCacheFile {
            cache_schema_version: CACHE_SCHEMA_VERSION,
            entries,
        };
        let Ok(serialized) = toml::to_string_pretty(&payload) else {
            return;
        };

        let tmp_path = path.with_extension("toml.tmp");
        if let Err(err) = fs::write(&tmp_path, serialized) {
            warn!(
                "failed to write temporary probe cache '{}': {err}",
                tmp_path.display()
            );
            return;
        }
        if let Err(err) = fs::rename(&tmp_path, path) {
            warn!("failed to commit probe cache '{}': {err}", path.display());
            let _ = fs::remove_file(&tmp_path);
        }
    }
}

impl QemuFactsProber for ProcessQemuFactsProber {
    fn probe(&self, installation: &QemuInstallation, arch: Architecture) -> QemuFacts {
        let binary = match arch {
            Architecture::X86_64 => installation.system_x86_64.clone(),
            Architecture::Aarch64 => {
                let name = if cfg!(target_os = "windows") {
                    "qemu-system-aarch64.exe"
                } else {
                    "qemu-system-aarch64"
                };
                installation
                    .system_x86_64
                    .parent()
                    .map(|p| p.join(name))
                    .unwrap_or_else(|| installation.root_dir.join(name))
            }
        };
        self.probe_with_metrics(&binary, arch)
            .map(|(facts, _)| facts)
            .unwrap_or_else(|_| QemuFacts {
                fingerprint: BinaryFingerprint {
                    path: binary,
                    size_bytes: 0,
                    mtime_unix_secs: 0,
                },
                version: SemVer::parse(&installation.version).unwrap_or_default(),
                target_arch: arch,
                completeness: ProbeCompleteness::FallbackOnly,
                accelerators: AccelBits::EMPTY,
                machines: BTreeSet::new(),
                cpu_models: BTreeSet::new(),
                devices: DeviceBits::EMPTY,
                tpm_backends: TpmBackendBits::EMPTY,
                displays: DisplayBits::EMPTY,
                firmwares: discover_firmwares(Some(&installation.root_dir), arch),
                swtpm: None,
                has_chardev_qemu_vdagent: false,
            })
    }
}

pub fn compute_fingerprint(binary: &Path) -> CoreResult<BinaryFingerprint> {
    let meta = fs::metadata(binary).map_err(|err| {
        CoreError::Qemu(format!(
            "failed to inspect QEMU binary '{}': {err}",
            binary.display()
        ))
    })?;
    let mtime_unix_secs = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    Ok(BinaryFingerprint {
        path: binary.to_path_buf(),
        size_bytes: meta.len(),
        mtime_unix_secs,
    })
}

struct CmdOutput {
    stdout: String,
    stderr: String,
    success: bool,
}

fn run_probe_cmd(binary: &Path, args: &[&str]) -> Option<CmdOutput> {
    let mut cmd = Command::new(binary);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let mut child = cmd.spawn().ok()?;
    let mut stdout_pipe = child.stdout.take();
    let mut stderr_pipe = child.stderr.take();

    // Drain pipes concurrently to avoid deadlocks when `-device help` or `-cpu help` fills OS pipe buffers.
    let stdout_handle = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(ref mut pipe) = stdout_pipe {
            let _ = pipe.read_to_end(&mut buf);
        }
        String::from_utf8_lossy(&buf).into_owned()
    });
    let stderr_handle = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(ref mut pipe) = stderr_pipe {
            let _ = pipe.read_to_end(&mut buf);
        }
        String::from_utf8_lossy(&buf).into_owned()
    });

    let deadline = Instant::now() + PROBE_TIMEOUT;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    break None;
                }
                std::thread::sleep(Duration::from_millis(15));
            }
            Err(_) => {
                let _ = child.kill();
                break None;
            }
        }
    };

    let stdout = stdout_handle.join().unwrap_or_default();
    let stderr = stderr_handle.join().unwrap_or_default();
    let status = status?;

    Some(CmdOutput {
        stdout,
        stderr,
        success: status.success(),
    })
}

fn parse_swtpm_version(stdout: &str) -> Option<SemVer> {
    for token in stdout.split_whitespace() {
        let cleaned =
            token.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '.' && c != '-');
        if cleaned.chars().next().is_some_and(|c| c.is_ascii_digit())
            && cleaned.contains('.')
            && let Some(ver) = SemVer::parse(cleaned)
        {
            return Some(ver);
        }
    }
    None
}

/// Pure parser for `qemu-system-* -accel help`.
pub fn parse_accelerators(stdout: &str, _stderr: &str, success: bool) -> AccelBits {
    if !success {
        return AccelBits::EMPTY;
    }
    let mut bits = AccelBits::EMPTY;
    for line in stdout.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty()
            || trimmed
                .to_ascii_lowercase()
                .starts_with("accelerators supported")
        {
            continue;
        }
        let Some(token) = trimmed.split_whitespace().next() else {
            continue;
        };
        match token.to_ascii_lowercase().as_str() {
            "kvm" => bits.insert(AccelBits::KVM),
            "whpx" => bits.insert(AccelBits::WHPX),
            "hvf" => bits.insert(AccelBits::HVF),
            "tcg" => bits.insert(AccelBits::TCG),
            _ => {}
        }
    }
    bits
}

/// Pure parser for `qemu-system-* -machine help`.
pub fn parse_machines(stdout: &str, _stderr: &str, success: bool) -> BTreeSet<String> {
    let mut machines = BTreeSet::new();
    if !success {
        return machines;
    }
    for line in stdout.lines() {
        if line.starts_with("  ") || line.starts_with('\t') {
            continue;
        }
        let trimmed = line.trim();
        if trimmed.is_empty()
            || trimmed
                .to_ascii_lowercase()
                .starts_with("supported machines")
        {
            continue;
        }
        if let Some(token) = trimmed.split_whitespace().next() {
            machines.insert(token.to_string());
        }
    }
    machines
}

/// Pure parser for `qemu-system-* -cpu help`.
/// Stops strictly at `Recognized CPUID flags:` / `Available CPU flags:` so feature flags are never mixed with models.
pub fn parse_cpu_models(stdout: &str, _stderr: &str, success: bool) -> BTreeSet<String> {
    let mut models = BTreeSet::new();
    if !success {
        return models;
    }
    let mut in_models_section = false;
    for line in stdout.lines() {
        let trimmed = line.trim();
        let lower = trimmed.to_ascii_lowercase();
        if lower.starts_with("recognized cpuid flags")
            || lower.starts_with("available cpu flags")
            || lower.starts_with("recognized cpu flags")
        {
            break;
        }
        if lower.starts_with("available cpus:") {
            in_models_section = true;
            continue;
        }
        if trimmed.is_empty() {
            continue;
        }
        if !in_models_section {
            // x86_64 format: "x86 Westmere  ..." or "Available CPUs:"
            if let Some(rest) = trimmed.strip_prefix("x86 ")
                && let Some(token) = rest.split_whitespace().next()
            {
                models.insert(token.to_string());
            }
            continue;
        }
        // Inside `Available CPUs:` section
        let rest = trimmed.strip_prefix("x86 ").unwrap_or(trimmed);
        if let Some(token) = rest.split_whitespace().next() {
            models.insert(token.to_string());
        }
    }
    models
}

/// Pure parser for `qemu-system-* -device help`.
pub fn parse_devices(stdout: &str, _stderr: &str, success: bool) -> DeviceBits {
    let mut bits = DeviceBits::EMPTY;
    if !success {
        return bits;
    }
    for line in stdout.lines() {
        let Some(pos) = line.find("name \"") else {
            continue;
        };
        let rest = &line[pos + 6..];
        let Some(end) = rest.find('"') else {
            continue;
        };
        match &rest[..end] {
            "virtio-vga" => bits.insert(DeviceBits::VIRTIO_VGA),
            "virtio-gpu-pci" => bits.insert(DeviceBits::VIRTIO_GPU_PCI),
            "virtio-net-pci" => bits.insert(DeviceBits::VIRTIO_NET_PCI),
            "e1000" => bits.insert(DeviceBits::E1000),
            "rtl8139" => bits.insert(DeviceBits::RTL8139),
            "tpm-crb" => bits.insert(DeviceBits::TPM_CRB),
            "tpm-tis" => bits.insert(DeviceBits::TPM_TIS),
            "tpm-tis-device" => bits.insert(DeviceBits::TPM_TIS_DEVICE),
            "qemu-xhci" => bits.insert(DeviceBits::QEMU_XHCI),
            "usb-tablet" => bits.insert(DeviceBits::USB_TABLET),
            "usb-kbd" => bits.insert(DeviceBits::USB_KBD),
            "cfi.pflash01" => bits.insert(DeviceBits::CFI_PFLASH01),
            "VGA" => bits.insert(DeviceBits::VGA),
            "bochs-display" => bits.insert(DeviceBits::BOCHS_DISPLAY),
            "ramfb" => bits.insert(DeviceBits::RAMFB),
            "virtio-serial-pci" => bits.insert(DeviceBits::VIRTIO_SERIAL_PCI),
            _ => {}
        }
    }
    bits
}

/// Pure parser for `qemu-system-* -tpmdev help`.
/// Returns `(TpmBackendBits, probe_ok)`. An `invalid option` / unsupported TPM error on Windows builds
/// is treated as a clean `TpmBackendBits::EMPTY` with `probe_ok = true` (not a probe crash).
pub fn parse_tpm_backends(stdout: &str, stderr: &str, success: bool) -> (TpmBackendBits, bool) {
    if !success {
        let lower_err = stderr.to_ascii_lowercase();
        if lower_err.contains("invalid option")
            || lower_err.contains("tpm")
            || lower_err.contains("not supported")
        {
            return (TpmBackendBits::EMPTY, true);
        }
        return (TpmBackendBits::EMPTY, false);
    }

    let mut bits = TpmBackendBits::EMPTY;
    for line in stdout.lines() {
        let trimmed = line.trim();
        let lower = trimmed.to_ascii_lowercase();
        if trimmed.is_empty() || lower.starts_with("supported tpm") {
            continue;
        }
        if let Some(token) = trimmed.split_whitespace().next() {
            match token.to_ascii_lowercase().as_str() {
                "emulator" => bits.insert(TpmBackendBits::EMULATOR),
                "passthrough" => bits.insert(TpmBackendBits::PASSTHROUGH),
                _ => {}
            }
        }
    }
    (bits, true)
}

/// Pure parser for `qemu-system-* -chardev help` detecting the `qemu-vdagent` backend.
pub fn parse_chardev_qemu_vdagent(stdout: &str, stderr: &str, success: bool) -> bool {
    if !success {
        return false;
    }
    let has_token = |text: &str| {
        text.lines().any(|line| {
            line.split_whitespace()
                .next()
                .is_some_and(|token| token.eq_ignore_ascii_case("qemu-vdagent"))
        })
    };
    has_token(stdout) || has_token(stderr)
}

/// Pure parser for `qemu-system-* -display help`.
pub fn parse_displays(stdout: &str, _stderr: &str, success: bool) -> DisplayBits {
    let mut bits = DisplayBits::EMPTY;
    if !success {
        return bits;
    }
    for line in stdout.lines() {
        let trimmed = line.trim();
        let lower = trimmed.to_ascii_lowercase();
        if trimmed.is_empty() || lower.starts_with("available display") {
            continue;
        }
        if let Some(token) = trimmed.split_whitespace().next() {
            match token.to_ascii_lowercase().as_str() {
                "gtk" => bits.insert(DisplayBits::GTK),
                "cocoa" => bits.insert(DisplayBits::COCOA),
                "sdl" => bits.insert(DisplayBits::SDL),
                "spice-app" | "spice" => bits.insert(DisplayBits::SPICE),
                "vnc" => bits.insert(DisplayBits::VNC),
                "none" => bits.insert(DisplayBits::NONE),
                _ => {}
            }
        }
    }
    bits
}
