use std::collections::{BTreeSet, HashMap, VecDeque};
use std::io::{BufRead, BufReader, Read};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};

use rustq_compat::facts::{AcceleratorAvailability, AcceleratorProbe};
use rustq_compat::{
    AccelBits, AuxMediaPlan, BinaryFingerprint, CompatEngine, CompatRequest, CpuFeatureBits,
    CpuTopology, CpuVendor, DefaultCompatEngine, DeviceBits, DisplayBits, FirmwarePlan,
    HostCpuFacts, HostFacts, HostMemoryFacts, HostOsInfo, IsaLevel, LaunchPlan, PlannedVmLauncher,
    PolicyMode, ProbeCompleteness, QemuFacts, SemVer, TpmBackendBits, TpmPlan,
};
use rustq_core::{
    AcceleratorKind, Architecture, CoreError, CoreResult, DisplayWindowMode, PlatformProvider,
    QemuInstallation, VmProcessInfo, VmProcessManager, VmRunState, VmSpec,
};

use crate::emit::{
    EmittedFirmwarePaths, emit_launch_plan_with_display_mode, emit_launch_plan_with_paths,
};
use crate::firmware::OvmfLocator;
use crate::qmp::{QmpClient, allocate_vnc_port};
use crate::tpm::{SwtpmLocator, SwtpmProcess};
use crate::win11_assist::{ensure_win11_assist_iso, vm_win11_assist_iso_path};

const MAX_LOG_LINES_PER_VM: usize = 500;

struct ManagedVmProcess {
    child: Child,
    qmp_port: Option<u16>,
    vnc_port: Option<u16>,
    display_mode: DisplayWindowMode,
    paused: bool,
    swtpm: Option<SwtpmProcess>,
}

type LogStore = Arc<Mutex<HashMap<String, VecDeque<String>>>>;
type ExitCodeStore = Arc<Mutex<HashMap<String, i32>>>;

/// Spawns and tracks active local QEMU child processes with isolated QMP control endpoints
/// and circular `stdout`/`stderr` diagnostic log buffers.
pub struct LocalVmProcessManager {
    platform: Arc<dyn PlatformProvider>,
    children: Mutex<HashMap<String, ManagedVmProcess>>,
    logs: LogStore,
    exit_codes: ExitCodeStore,
}

impl LocalVmProcessManager {
    pub fn new(platform: Arc<dyn PlatformProvider>) -> Self {
        Self {
            platform,
            children: Mutex::new(HashMap::new()),
            logs: Arc::new(Mutex::new(HashMap::new())),
            exit_codes: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    fn append_log(logs: &LogStore, vm_id: &str, line: String) {
        if let Ok(mut guard) = logs.lock() {
            let buf = guard.entry(vm_id.to_string()).or_default();
            if buf.len() >= MAX_LOG_LINES_PER_VM {
                buf.pop_front();
            }
            buf.push_back(line);
        }
    }

    fn spawn_stream_reader<R: Read + Send + 'static>(
        logs: LogStore,
        vm_id: String,
        stream_tag: &'static str,
        reader: R,
    ) {
        std::thread::spawn(move || {
            let buf_reader = BufReader::new(reader);
            for line in buf_reader.lines().map_while(Result::ok) {
                let trimmed = line.trim_end();
                if !trimmed.is_empty() {
                    Self::append_log(&logs, &vm_id, format!("[{stream_tag}] {trimmed}"));
                }
            }
        });
    }

    fn resolve_system_binary(
        &self,
        installation: &QemuInstallation,
        arch: Architecture,
    ) -> CoreResult<PathBuf> {
        match arch {
            Architecture::X86_64 => Ok(installation.system_x86_64.clone()),
            Architecture::Aarch64 => {
                let candidate = installation
                    .root_dir
                    .join(self.platform.executable_name(arch.qemu_binary_stem()));
                if candidate.is_file() {
                    Ok(candidate)
                } else {
                    Err(CoreError::Qemu(format!(
                        "binary '{}' not found in '{}'",
                        self.platform.executable_name(arch.qemu_binary_stem()),
                        installation.root_dir.display()
                    )))
                }
            }
        }
    }

    fn binary_label(&self, installation: Option<&QemuInstallation>, arch: Architecture) -> String {
        match installation {
            Some(inst) if arch == Architecture::X86_64 => inst.system_x86_64.display().to_string(),
            Some(inst) => inst
                .root_dir
                .join(self.platform.executable_name(arch.qemu_binary_stem()))
                .display()
                .to_string(),
            None => self.platform.executable_name(arch.qemu_binary_stem()),
        }
    }

    fn prune_exited(
        map: &mut HashMap<String, ManagedVmProcess>,
        logs: &LogStore,
        exit_codes: &ExitCodeStore,
    ) {
        map.retain(|vm_id, proc| match proc.child.try_wait() {
            Ok(None) => true,
            Ok(Some(status)) => {
                if let Some(code) = status.code()
                    && let Ok(mut codes) = exit_codes.lock()
                {
                    codes.insert(vm_id.clone(), code);
                }
                if let Some(mut tpm) = proc.swtpm.take() {
                    tpm.stop();
                }
                Self::append_log(
                    logs,
                    vm_id,
                    format!("[rustq] QEMU process exited ({status})"),
                );
                false
            }
            Err(_) => {
                if let Some(mut tpm) = proc.swtpm.take() {
                    tpm.stop();
                }
                false
            }
        });
    }

    fn qmp_port_for(&self, vm_id: &str) -> CoreResult<u16> {
        let mut guard = self
            .children
            .lock()
            .map_err(|_| CoreError::Qemu("VM process table lock poisoned".into()))?;
        Self::prune_exited(&mut guard, &self.logs, &self.exit_codes);

        let proc = guard
            .get(vm_id)
            .ok_or_else(|| CoreError::Qemu(format!("virtual machine '{vm_id}' is not running")))?;
        proc.qmp_port.ok_or_else(|| {
            CoreError::Qemu(format!(
                "QMP control endpoint is unavailable for virtual machine '{vm_id}'"
            ))
        })
    }

    /// Builds a minimal fallback [`LaunchPlan`] for legacy [`VmProcessManager::start_vm`] and
    /// [`VmProcessManager::command_preview`] callers by delegating directly to `DefaultCompatEngine`.
    fn resolve_fallback_plan(
        &self,
        spec: &VmSpec,
        resolved_accelerator: AcceleratorKind,
    ) -> LaunchPlan {
        let caps = self.platform.capabilities();
        let host_arch = caps.default_architecture();
        let host_os = if caps.os_name.eq_ignore_ascii_case("macos") {
            HostOsInfo::MacOs {
                version: None,
                hvf_supported: rustq_compat::TriState::Unknown,
            }
        } else if caps.os_name.eq_ignore_ascii_case("windows") {
            HostOsInfo::Windows {
                build: None,
                whpx_enabled: rustq_compat::TriState::Unknown,
            }
        } else {
            HostOsInfo::Other {
                name: caps.os_name.clone(),
            }
        };
        let host = HostFacts {
            os: host_os,
            arch: host_arch,
            cpu: HostCpuFacts {
                vendor: CpuVendor::Unknown,
                topology: CpuTopology::Uniform {
                    logical_cpus: caps.logical_cpus,
                    physical_cores: None,
                },
                isa_level: match host_arch {
                    Architecture::X86_64 => IsaLevel::X86V2,
                    Architecture::Aarch64 => IsaLevel::Arm64V8,
                },
                features: CpuFeatureBits::EMPTY,
                logical_cpus: caps.logical_cpus,
                brand_string: caps.cpu_model.clone(),
            },
            memory: HostMemoryFacts {
                total_mib: caps.total_memory_mib,
                available_mib: None,
            },
            accelerators: vec![
                AcceleratorProbe {
                    kind: resolved_accelerator,
                    availability: AcceleratorAvailability::Available,
                },
                AcceleratorProbe {
                    kind: AcceleratorKind::Tcg,
                    availability: AcceleratorAvailability::Available,
                },
            ],
        };

        let qemu = QemuFacts {
            fingerprint: BinaryFingerprint {
                path: PathBuf::from(
                    self.platform
                        .executable_name(spec.architecture.qemu_binary_stem()),
                ),
                size_bytes: 0,
                mtime_unix_secs: 0,
            },
            version: SemVer::new(0, 0, 0),
            target_arch: spec.architecture,
            completeness: ProbeCompleteness::FallbackOnly,
            accelerators: AccelBits::EMPTY,
            machines: BTreeSet::new(),
            cpu_models: BTreeSet::new(),
            devices: DeviceBits::EMPTY,
            tpm_backends: TpmBackendBits::EMPTY,
            displays: DisplayBits::EMPTY,
            firmwares: Vec::new(),
            swtpm: None,
            has_chardev_qemu_vdagent: false,
        };

        let mut pinned_spec = spec.clone();
        pinned_spec.accelerator = resolved_accelerator;

        let engine = DefaultCompatEngine::new();
        engine
            .resolve(&CompatRequest {
                host: &host,
                qemu: &qemu,
                spec: &pinned_spec,
                iso_facts: None,
                policy: PolicyMode::Automatic,
            })
            .plan
    }
}

impl PlannedVmLauncher for LocalVmProcessManager {
    fn start_with_plan(
        &self,
        installation: &QemuInstallation,
        plan: &LaunchPlan,
    ) -> CoreResult<VmProcessInfo> {
        self.start_with_plan_mode(installation, plan, DisplayWindowMode::Embedded)
    }

    fn start_with_plan_mode(
        &self,
        installation: &QemuInstallation,
        plan: &LaunchPlan,
        display_mode: DisplayWindowMode,
    ) -> CoreResult<VmProcessInfo> {
        let mut guard = self
            .children
            .lock()
            .map_err(|_| CoreError::Qemu("VM process table lock poisoned".into()))?;
        Self::prune_exited(&mut guard, &self.logs, &self.exit_codes);

        if guard.contains_key(&plan.vm_id) {
            return Err(CoreError::Qemu(format!(
                "virtual machine '{}' is already running",
                plan.vm_name
            )));
        }

        if !plan.disk_path.is_file() {
            return Err(CoreError::Qemu(format!(
                "virtual disk '{}' was not found",
                plan.disk_path.display()
            )));
        }

        for extra in &plan.extra_disks {
            if !extra.path.is_file() {
                return Err(CoreError::Qemu(format!(
                    "secondary virtual disk '{}' was not found",
                    extra.path.display()
                )));
            }
        }

        let vm_dir = plan
            .disk_path
            .parent()
            .unwrap_or_else(|| self.platform.directories().machines_dir.as_path());

        let (combined_bios_path, nvram_path): (Option<PathBuf>, Option<PathBuf>) =
            match &plan.firmware {
                FirmwarePlan::LegacyBios => (None, None),
                FirmwarePlan::CombinedBios {
                    code_path,
                    vars_template_path,
                    secure,
                    ..
                } => {
                    let combined = OvmfLocator::prepare_whpx_combined_bios_for_security(
                        vm_dir,
                        code_path,
                        vars_template_path.as_deref(),
                        *secure,
                    )?;
                    (Some(combined), None)
                }
                FirmwarePlan::SplitPflash {
                    vars_template_path,
                    secure,
                    ..
                } => {
                    let nvram = match vars_template_path {
                        Some(template) => Some(OvmfLocator::prepare_vm_nvram_for_security(
                            vm_dir, template, *secure,
                        )?),
                        None => None,
                    };
                    (None, nvram)
                }
            };

        let swtpm_process = match &plan.tpm {
            TpmPlan::Disabled => None,
            TpmPlan::SwtpmEmulator { swtpm_binary, .. } => {
                let proc = SwtpmProcess::spawn(swtpm_binary, vm_dir)?;
                Self::append_log(
                    &self.logs,
                    &plan.vm_id,
                    format!(
                        "[rustq] started TPM 2.0 emulator '{}' (socket: {})",
                        swtpm_binary.display(),
                        proc.socket_path().display()
                    ),
                );
                Some(proc)
            }
        };

        let assist_iso_path: Option<PathBuf> = plan
            .auxiliary_media
            .first()
            .map(|media| {
                let AuxMediaPlan::Win11UnattendIso {
                    bypass_tpm,
                    bypass_secboot,
                    bypass_ram,
                    bypass_cpu,
                } = *media;
                let path = ensure_win11_assist_iso(
                    vm_dir,
                    plan.architecture,
                    bypass_tpm,
                    bypass_secboot,
                    bypass_ram,
                    bypass_cpu,
                )?;
                Self::append_log(
                    &self.logs,
                    &plan.vm_id,
                    format!("[rustq] attached Win11 assist ISO: {}", path.display()),
                );
                Ok::<PathBuf, CoreError>(path)
            })
            .transpose()?;

        let binary = self.resolve_system_binary(installation, plan.architecture)?;
        let qmp_port = QmpClient::allocate_ephemeral_port();
        let vnc_port = allocate_vnc_port();
        let tpm_sock_ref = swtpm_process.as_ref().map(SwtpmProcess::socket_path);
        let firmware_paths = EmittedFirmwarePaths {
            combined_bios_path: combined_bios_path.as_deref(),
            nvram_path: nvram_path.as_deref(),
            assist_iso_path: assist_iso_path.as_deref(),
        };
        let args = emit_launch_plan_with_display_mode(
            plan,
            qmp_port,
            vnc_port,
            tpm_sock_ref,
            firmware_paths,
            display_mode,
        );

        Self::append_log(
            &self.logs,
            &plan.vm_id,
            format!("[rustq] launching: {} {}", binary.display(), args.join(" ")),
        );

        let mut cmd = Command::new(&binary);
        cmd.args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = cmd.spawn().map_err(|err| {
            let msg = format!("failed to launch '{}': {err}", binary.display());
            Self::append_log(&self.logs, &plan.vm_id, format!("[rustq] error: {msg}"));
            CoreError::Qemu(msg)
        })?;

        if let Some(stdout) = child.stdout.take() {
            Self::spawn_stream_reader(Arc::clone(&self.logs), plan.vm_id.clone(), "stdout", stdout);
        }
        if let Some(stderr) = child.stderr.take() {
            Self::spawn_stream_reader(Arc::clone(&self.logs), plan.vm_id.clone(), "stderr", stderr);
        }

        let pid = child.id();
        guard.insert(
            plan.vm_id.clone(),
            ManagedVmProcess {
                child,
                qmp_port,
                vnc_port,
                display_mode,
                paused: false,
                swtpm: swtpm_process,
            },
        );

        Ok(VmProcessInfo {
            vm_id: plan.vm_id.clone(),
            pid,
            qmp_port,
            vnc_port,
            display_mode,
        })
    }

    fn preview_plan(
        &self,
        installation: Option<&QemuInstallation>,
        plan: &LaunchPlan,
    ) -> CoreResult<String> {
        let binary_label = self.binary_label(installation, plan.architecture);
        let vm_dir = plan
            .disk_path
            .parent()
            .unwrap_or_else(|| self.platform.directories().machines_dir.as_path());

        let (combined_bios_path, nvram_path): (Option<PathBuf>, Option<PathBuf>) =
            match &plan.firmware {
                FirmwarePlan::LegacyBios => (None, None),
                FirmwarePlan::CombinedBios {
                    code_path,
                    vars_template_path,
                    secure,
                    ..
                } => {
                    let bios = if vars_template_path.is_some() {
                        OvmfLocator::whpx_combined_bios_path_for_security(vm_dir, *secure)
                    } else {
                        code_path.clone()
                    };
                    (Some(bios), None)
                }
                FirmwarePlan::SplitPflash {
                    vars_template_path,
                    secure,
                    ..
                } => {
                    let nvram = vars_template_path
                        .as_ref()
                        .map(|_| OvmfLocator::vm_nvram_path(vm_dir, *secure));
                    (None, nvram)
                }
            };

        let tpm_preview_socket = matches!(plan.tpm, TpmPlan::SwtpmEmulator { .. })
            .then(|| SwtpmLocator::vm_socket_path(vm_dir));

        let assist_iso_preview = plan
            .auxiliary_media
            .iter()
            .any(|m| matches!(m, AuxMediaPlan::Win11UnattendIso { .. }))
            .then(|| vm_win11_assist_iso_path(vm_dir));

        let firmware_paths = EmittedFirmwarePaths {
            combined_bios_path: combined_bios_path.as_deref(),
            nvram_path: nvram_path.as_deref(),
            assist_iso_path: assist_iso_preview.as_deref(),
        };
        let args =
            emit_launch_plan_with_paths(plan, None, tpm_preview_socket.as_deref(), firmware_paths);

        let formatted_args: Vec<String> = args
            .into_iter()
            .map(|arg| {
                if arg.contains(' ') {
                    format!("\"{arg}\"")
                } else {
                    arg
                }
            })
            .collect();

        Ok(format!("{binary_label} {}", formatted_args.join(" ")))
    }
}

impl VmProcessManager for LocalVmProcessManager {
    fn start_vm(
        &self,
        installation: &QemuInstallation,
        spec: &VmSpec,
        resolved_accelerator: AcceleratorKind,
    ) -> CoreResult<VmProcessInfo> {
        spec.validate()?;
        let plan = self.resolve_fallback_plan(spec, resolved_accelerator);
        self.start_with_plan(installation, &plan)
    }

    fn stop_vm(&self, vm_id: &str) -> CoreResult<()> {
        let mut proc = {
            let mut guard = self
                .children
                .lock()
                .map_err(|_| CoreError::Qemu("VM process table lock poisoned".into()))?;
            guard.remove(vm_id)
        };

        if let Some(ref mut proc) = proc {
            if let Ok(None) = proc.child.try_wait() {
                let mut exited_cleanly = false;
                if let Some(port) = proc.qmp_port
                    && QmpClient::quit(port).is_ok()
                {
                    for _ in 0..20 {
                        if !matches!(proc.child.try_wait(), Ok(None)) {
                            exited_cleanly = true;
                            break;
                        }
                        std::thread::sleep(std::time::Duration::from_millis(100));
                    }
                }
                if exited_cleanly {
                    Self::append_log(
                        &self.logs,
                        vm_id,
                        "[rustq] QEMU process stopped cleanly".into(),
                    );
                } else {
                    let _ = proc.child.kill();
                    let _ = proc.child.wait();
                    Self::append_log(
                        &self.logs,
                        vm_id,
                        "[rustq] QEMU process force-stopped".into(),
                    );
                }
            }
            if let Some(mut tpm) = proc.swtpm.take() {
                tpm.stop();
            }
        }

        Ok(())
    }

    fn shutdown_vm_acpi(&self, vm_id: &str) -> CoreResult<()> {
        let (port, was_paused) = {
            let mut guard = self
                .children
                .lock()
                .map_err(|_| CoreError::Qemu("VM process table lock poisoned".into()))?;
            Self::prune_exited(&mut guard, &self.logs, &self.exit_codes);
            let proc = guard.get_mut(vm_id).ok_or_else(|| {
                CoreError::Qemu(format!("virtual machine '{vm_id}' is not running"))
            })?;
            let port = proc.qmp_port.ok_or_else(|| {
                CoreError::Qemu(format!(
                    "control endpoint is unavailable for virtual machine '{vm_id}'"
                ))
            })?;
            let paused = proc.paused;
            proc.paused = false;
            (port, paused)
        };
        if was_paused {
            let _ = QmpClient::resume(port);
        }
        Self::append_log(
            &self.logs,
            vm_id,
            "[rustq] requesting graceful guest shutdown".into(),
        );
        QmpClient::system_powerdown(port)
    }

    fn reset_vm(&self, vm_id: &str) -> CoreResult<()> {
        let port = self.qmp_port_for(vm_id)?;
        Self::append_log(
            &self.logs,
            vm_id,
            "[rustq] QMP: sending system_reset".into(),
        );
        QmpClient::system_reset(port)
    }

    fn pause_vm(&self, vm_id: &str) -> CoreResult<()> {
        let port = self.qmp_port_for(vm_id)?;
        QmpClient::pause(port)?;
        if let Ok(mut guard) = self.children.lock()
            && let Some(proc) = guard.get_mut(vm_id)
        {
            proc.paused = true;
        }
        Self::append_log(&self.logs, vm_id, "[rustq] QMP: VM paused".into());
        Ok(())
    }

    fn resume_vm(&self, vm_id: &str) -> CoreResult<()> {
        let port = self.qmp_port_for(vm_id)?;
        QmpClient::resume(port)?;
        if let Ok(mut guard) = self.children.lock()
            && let Some(proc) = guard.get_mut(vm_id)
        {
            proc.paused = false;
        }
        Self::append_log(&self.logs, vm_id, "[rustq] QMP: VM resumed".into());
        Ok(())
    }

    fn vm_run_state(&self, vm_id: &str) -> VmRunState {
        let Ok(mut guard) = self.children.lock() else {
            return VmRunState::Stopped;
        };
        Self::prune_exited(&mut guard, &self.logs, &self.exit_codes);

        let Some(proc) = guard.get_mut(vm_id) else {
            return VmRunState::Stopped;
        };

        if let Some(port) = proc.qmp_port
            && let Ok(state) = QmpClient::query_status(port)
        {
            proc.paused = state == VmRunState::Paused;
            return state;
        }

        if proc.paused {
            VmRunState::Paused
        } else {
            VmRunState::Running
        }
    }

    fn running_vm_ids(&self) -> Vec<String> {
        let Ok(mut guard) = self.children.lock() else {
            return Vec::new();
        };
        Self::prune_exited(&mut guard, &self.logs, &self.exit_codes);
        guard.keys().cloned().collect()
    }

    fn vm_logs(&self, vm_id: &str) -> Vec<String> {
        let Ok(guard) = self.logs.lock() else {
            return Vec::new();
        };
        guard
            .get(vm_id)
            .map(|buf| buf.iter().cloned().collect())
            .unwrap_or_default()
    }

    fn clear_vm_logs(&self, vm_id: &str) {
        if let Ok(mut guard) = self.logs.lock()
            && let Some(buf) = guard.get_mut(vm_id)
        {
            buf.clear();
        }
    }

    fn last_exit_code(&self, vm_id: &str) -> Option<i32> {
        self.exit_codes
            .lock()
            .ok()
            .and_then(|guard| guard.get(vm_id).copied())
    }

    fn vnc_port(&self, vm_id: &str) -> Option<u16> {
        let mut guard = self.children.lock().ok()?;
        Self::prune_exited(&mut guard, &self.logs, &self.exit_codes);
        guard.get(vm_id)?.vnc_port
    }

    fn pid(&self, vm_id: &str) -> Option<u32> {
        let mut guard = self.children.lock().ok()?;
        Self::prune_exited(&mut guard, &self.logs, &self.exit_codes);
        guard.get(vm_id).map(|proc| proc.child.id())
    }

    fn display_mode(&self, vm_id: &str) -> DisplayWindowMode {
        let Ok(mut guard) = self.children.lock() else {
            return DisplayWindowMode::Embedded;
        };
        Self::prune_exited(&mut guard, &self.logs, &self.exit_codes);
        guard
            .get(vm_id)
            .map(|proc| proc.display_mode)
            .unwrap_or(DisplayWindowMode::Embedded)
    }

    fn command_preview(
        &self,
        installation: Option<&QemuInstallation>,
        spec: &VmSpec,
        resolved_accelerator: AcceleratorKind,
    ) -> CoreResult<String> {
        spec.validate()?;
        let plan = self.resolve_fallback_plan(spec, resolved_accelerator);
        self.preview_plan(installation, &plan)
    }
}
