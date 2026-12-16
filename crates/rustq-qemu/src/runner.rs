use std::collections::HashMap;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};

use rustq_core::{
    AcceleratorKind, Architecture, CoreError, CoreResult, PlatformProvider, QemuInstallation,
    VmProcessInfo, VmProcessManager, VmSpec,
};

use crate::command::QemuCommandBuilder;

/// Spawns and tracks active local QEMU child processes.
pub struct LocalVmProcessManager {
    platform: Arc<dyn PlatformProvider>,
    children: Mutex<HashMap<String, Child>>,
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

    fn prune_exited(map: &mut HashMap<String, Child>) {
        map.retain(|_, child| matches!(child.try_wait(), Ok(None)));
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

        let binary = self.resolve_system_binary(installation, spec.architecture)?;
        let args = QemuCommandBuilder::build_run_args(spec, resolved_accelerator)?;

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
        guard.insert(spec.id.clone(), child);

        Ok(VmProcessInfo {
            vm_id: spec.id.clone(),
            pid,
        })
    }

    fn stop_vm(&self, vm_id: &str) -> CoreResult<()> {
        let mut guard = self
            .children
            .lock()
            .map_err(|_| CoreError::Qemu("VM process table lock poisoned".into()))?;

        if let Some(mut child) = guard.remove(vm_id)
            && let Ok(None) = child.try_wait()
        {
            let _ = child.kill();
            let _ = child.wait();
        }

        Ok(())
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
