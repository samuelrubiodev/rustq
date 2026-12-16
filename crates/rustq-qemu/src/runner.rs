use std::collections::HashMap;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};

use rustq_core::{
    AcceleratorKind, Architecture, CoreError, CoreResult, PlatformProvider, QemuInstallation,
    VmProcessInfo, VmProcessManager, VmRunState, VmSpec,
};

use crate::command::QemuCommandBuilder;
use crate::qmp::QmpClient;

struct ManagedVmProcess {
    child: Child,
    qmp_port: Option<u16>,
    paused: bool,
}

/// Spawns and tracks active local QEMU child processes with isolated QMP control endpoints.
pub struct LocalVmProcessManager {
    platform: Arc<dyn PlatformProvider>,
    children: Mutex<HashMap<String, ManagedVmProcess>>,
}

impl LocalVmProcessManager {
    pub fn new(platform: Arc<dyn PlatformProvider>) -> Self {
        Self {
            platform,
            children: Mutex::new(HashMap::new()),
        }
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

    fn prune_exited(map: &mut HashMap<String, ManagedVmProcess>) {
        map.retain(|_, proc| matches!(proc.child.try_wait(), Ok(None)));
    }

    fn qmp_port_for(&self, vm_id: &str) -> CoreResult<u16> {
        let mut guard = self
            .children
            .lock()
            .map_err(|_| CoreError::Qemu("VM process table lock poisoned".into()))?;
        Self::prune_exited(&mut guard);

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
        Self::prune_exited(&mut guard);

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

        let binary = self.resolve_system_binary(installation, spec.architecture)?;
        let qmp_port = QmpClient::allocate_ephemeral_port();
        let args =
            QemuCommandBuilder::build_run_args_with_qmp(spec, resolved_accelerator, qmp_port)?;

        let child = Command::new(&binary)
            .args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|err| {
                CoreError::Qemu(format!("failed to launch '{}': {err}", binary.display()))
            })?;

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
        }

        Ok(())
    }

    fn shutdown_vm_acpi(&self, vm_id: &str) -> CoreResult<()> {
        let port = self.qmp_port_for(vm_id)?;
        QmpClient::system_powerdown(port)
    }

    fn reset_vm(&self, vm_id: &str) -> CoreResult<()> {
        let port = self.qmp_port_for(vm_id)?;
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
        Ok(())
    }

    fn vm_run_state(&self, vm_id: &str) -> VmRunState {
        let Ok(mut guard) = self.children.lock() else {
            return VmRunState::Stopped;
        };
        Self::prune_exited(&mut guard);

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
        Self::prune_exited(&mut guard);
        guard.keys().cloned().collect()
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

        let args = QemuCommandBuilder::build_run_args(spec, resolved_accelerator)?;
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
