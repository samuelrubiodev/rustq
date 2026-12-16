use std::collections::{HashMap, VecDeque};
use std::io::{BufRead, BufReader, Read};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};

use rustq_core::{
    AcceleratorKind, Architecture, CoreError, CoreResult, FirmwareMode, PlatformProvider,
    QemuInstallation, VmProcessInfo, VmProcessManager, VmRunState, VmSpec,
};

use crate::command::QemuCommandBuilder;
use crate::firmware::OvmfLocator;
use crate::qmp::QmpClient;

const MAX_LOG_LINES_PER_VM: usize = 500;

struct ManagedVmProcess {
    child: Child,
    qmp_port: Option<u16>,
    paused: bool,
}

type LogStore = Arc<Mutex<HashMap<String, VecDeque<String>>>>;

/// Spawns and tracks active local QEMU child processes with isolated QMP control endpoints
/// and circular `stdout`/`stderr` diagnostic log buffers.
pub struct LocalVmProcessManager {
    platform: Arc<dyn PlatformProvider>,
    children: Mutex<HashMap<String, ManagedVmProcess>>,
    logs: LogStore,
}

impl LocalVmProcessManager {
    pub fn new(platform: Arc<dyn PlatformProvider>) -> Self {
        Self {
            platform,
            children: Mutex::new(HashMap::new()),
            logs: Arc::new(Mutex::new(HashMap::new())),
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

    fn prune_exited(map: &mut HashMap<String, ManagedVmProcess>, logs: &LogStore) {
        map.retain(|vm_id, proc| match proc.child.try_wait() {
            Ok(None) => true,
            Ok(Some(status)) => {
                Self::append_log(
                    logs,
                    vm_id,
                    format!("[rustq] QEMU process exited ({status})"),
                );
                false
            }
            Err(_) => false,
        });
    }

    fn qmp_port_for(&self, vm_id: &str) -> CoreResult<u16> {
        let mut guard = self
            .children
            .lock()
            .map_err(|_| CoreError::Qemu("VM process table lock poisoned".into()))?;
        Self::prune_exited(&mut guard, &self.logs);

        let proc = guard
            .get(vm_id)
            .ok_or_else(|| CoreError::Qemu(format!("virtual machine '{vm_id}' is not running")))?;
        proc.qmp_port.ok_or_else(|| {
            CoreError::Qemu(format!(
                "QMP control endpoint is unavailable for virtual machine '{vm_id}'"
            ))
        })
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

        let mut guard = self
            .children
            .lock()
            .map_err(|_| CoreError::Qemu("VM process table lock poisoned".into()))?;
        Self::prune_exited(&mut guard, &self.logs);

        if guard.contains_key(&spec.id) {
            return Err(CoreError::Qemu(format!(
                "virtual machine '{}' is already running",
                spec.name
            )));
        }

        if !spec.disk_path.is_file() {
            return Err(CoreError::Qemu(format!(
                "virtual disk '{}' was not found",
                spec.disk_path.display()
            )));
        }

        for extra in &spec.extra_disks {
            if !extra.path.is_file() {
                return Err(CoreError::Qemu(format!(
                    "secondary virtual disk '{}' was not found",
                    extra.path.display()
                )));
            }
        }

        let ovmf_resolved: Option<(PathBuf, Option<PathBuf>)> = if spec.firmware
            == FirmwareMode::Uefi
        {
            let found = OvmfLocator::locate(Some(&installation.root_dir), spec.architecture)
                    .ok_or_else(|| {
                        CoreError::Qemu(format!(
                            "UEFI (OVMF) firmware image not found for {} in '{}' or system firmware directories",
                            spec.architecture.label(),
                            installation.root_dir.display()
                        ))
                    })?;
            let vm_dir = spec
                .disk_path
                .parent()
                .unwrap_or_else(|| self.platform.directories().machines_dir.as_path());
            if resolved_accelerator == AcceleratorKind::Whpx {
                let combined = OvmfLocator::prepare_whpx_combined_bios(
                    vm_dir,
                    &found.code_path,
                    found.vars_template_path.as_deref(),
                )?;
                Some((combined, None))
            } else {
                let vars_path = match found.vars_template_path {
                    Some(template) => Some(OvmfLocator::prepare_vm_nvram(vm_dir, &template)?),
                    None => None,
                };
                Some((found.code_path, vars_path))
            }
        } else {
            None
        };

        let binary = self.resolve_system_binary(installation, spec.architecture)?;
        let qmp_port = QmpClient::allocate_ephemeral_port();
        let ovmf_ref = ovmf_resolved
            .as_ref()
            .map(|(code, vars)| (code.as_path(), vars.as_deref()));
        let caps = self.platform.capabilities();
        let args = QemuCommandBuilder::build_run_args_for_host(
            spec,
            resolved_accelerator,
            caps.cpu_profile,
            qmp_port,
            ovmf_ref,
        )?;

        if let Some(cpu_name) = &caps.cpu_model {
            Self::append_log(
                &self.logs,
                &spec.id,
                format!(
                    "[rustq] host CPU: {cpu_name} (profile: {})",
                    caps.cpu_profile.label()
                ),
            );
        }

        Self::append_log(
            &self.logs,
            &spec.id,
            format!("[rustq] launching: {} {}", binary.display(), args.join(" ")),
        );

        let mut child = Command::new(&binary)
            .args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|err| {
                let msg = format!("failed to launch '{}': {err}", binary.display());
                Self::append_log(&self.logs, &spec.id, format!("[rustq] error: {msg}"));
                CoreError::Qemu(msg)
            })?;

        if let Some(stdout) = child.stdout.take() {
            Self::spawn_stream_reader(Arc::clone(&self.logs), spec.id.clone(), "stdout", stdout);
        }
        if let Some(stderr) = child.stderr.take() {
            Self::spawn_stream_reader(Arc::clone(&self.logs), spec.id.clone(), "stderr", stderr);
        }

        let pid = child.id();
        guard.insert(
            spec.id.clone(),
            ManagedVmProcess {
                child,
                qmp_port,
                paused: false,
            },
        );

        Ok(VmProcessInfo {
            vm_id: spec.id.clone(),
            pid,
            qmp_port,
        })
    }

    fn stop_vm(&self, vm_id: &str) -> CoreResult<()> {
        let mut guard = self
            .children
            .lock()
            .map_err(|_| CoreError::Qemu("VM process table lock poisoned".into()))?;

        if let Some(mut proc) = guard.remove(vm_id)
            && let Ok(None) = proc.child.try_wait()
        {
            let _ = proc.child.kill();
            let _ = proc.child.wait();
            Self::append_log(
                &self.logs,
                vm_id,
                "[rustq] QEMU process force-stopped".into(),
            );
        }

        Ok(())
    }

    fn shutdown_vm_acpi(&self, vm_id: &str) -> CoreResult<()> {
        let port = self.qmp_port_for(vm_id)?;
        Self::append_log(
            &self.logs,
            vm_id,
            "[rustq] QMP: sending system_powerdown (ACPI)".into(),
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
        Self::prune_exited(&mut guard, &self.logs);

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
        Self::prune_exited(&mut guard, &self.logs);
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

    fn command_preview(
        &self,
        installation: Option<&QemuInstallation>,
        spec: &VmSpec,
        resolved_accelerator: AcceleratorKind,
    ) -> CoreResult<String> {
        let binary_label = match installation {
            Some(inst) if spec.architecture == Architecture::X86_64 => {
                inst.system_x86_64.display().to_string()
            }
            Some(inst) => inst
                .root_dir
                .join(
                    self.platform
                        .executable_name(spec.architecture.qemu_binary_stem()),
                )
                .display()
                .to_string(),
            None => self
                .platform
                .executable_name(spec.architecture.qemu_binary_stem()),
        };

        let ovmf_preview = if spec.firmware == FirmwareMode::Uefi {
            OvmfLocator::locate(
                installation.map(|i| i.root_dir.as_path()),
                spec.architecture,
            )
            .map(|found| {
                let vm_dir = spec
                    .disk_path
                    .parent()
                    .unwrap_or_else(|| self.platform.directories().machines_dir.as_path());
                if resolved_accelerator == AcceleratorKind::Whpx {
                    let bios = if found.vars_template_path.is_some() {
                        OvmfLocator::whpx_combined_bios_path(vm_dir)
                    } else {
                        found.code_path
                    };
                    (bios, None)
                } else {
                    let vars = found
                        .vars_template_path
                        .map(|_| vm_dir.join("ovmf-vars.fd"));
                    (found.code_path, vars)
                }
            })
        } else {
            None
        };
        let ovmf_ref = ovmf_preview
            .as_ref()
            .map(|(code, vars)| (code.as_path(), vars.as_deref()));

        let host_profile = self.platform.capabilities().cpu_profile;
        let args = QemuCommandBuilder::build_run_args_for_host(
            spec,
            resolved_accelerator,
            host_profile,
            None,
            ovmf_ref,
        )?;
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
