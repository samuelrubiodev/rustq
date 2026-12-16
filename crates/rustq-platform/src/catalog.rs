use std::fs;
use std::path::Path;

use rustq_core::{CoreError, CoreResult, MachineCatalog, VmSpec};

const VM_CONFIG_FILE: &str = "vm.toml";

/// Filesystem-backed VM catalog storing each machine as `<storage_dir>/<id>/vm.toml`.
#[derive(Debug, Default, Clone)]
pub struct TomlMachineCatalog;

impl TomlMachineCatalog {
    pub fn new() -> Self {
        Self
    }

    fn validate_vm_id(vm_id: &str) -> CoreResult<()> {
        if vm_id.trim().is_empty()
            || vm_id.contains('/')
            || vm_id.contains('\\')
            || vm_id.contains("..")
        {
            return Err(CoreError::Validation(format!("invalid VM id '{vm_id}'")));
        }
        Ok(())
    }
}

impl MachineCatalog for TomlMachineCatalog {
    fn list_machines(&self, storage_dir: &Path) -> CoreResult<Vec<VmSpec>> {
        if !storage_dir.exists() {
            return Ok(Vec::new());
        }

        let entries = fs::read_dir(storage_dir).map_err(|err| {
            CoreError::Persistence(format!(
                "failed to read machines directory '{}': {err}",
                storage_dir.display()
            ))
        })?;

        let mut machines = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let config_path = path.join(VM_CONFIG_FILE);
            if !config_path.is_file() {
                continue;
            }
            let raw = fs::read_to_string(&config_path).map_err(|err| {
                CoreError::Persistence(format!("failed to read '{}': {err}", config_path.display()))
            })?;
            let spec: VmSpec = toml::from_str(&raw).map_err(|err| {
                CoreError::Persistence(format!(
                    "failed to parse '{}': {err}",
                    config_path.display()
                ))
            })?;
            machines.push(spec);
        }

        machines.sort_by_key(|a| a.name.to_lowercase());
        Ok(machines)
    }

    fn save_machine(&self, storage_dir: &Path, spec: &VmSpec) -> CoreResult<()> {
        spec.validate()?;
        Self::validate_vm_id(&spec.id)?;

        let vm_dir = storage_dir.join(&spec.id);
        fs::create_dir_all(&vm_dir).map_err(|err| {
            CoreError::Persistence(format!(
                "failed to create VM directory '{}': {err}",
                vm_dir.display()
            ))
        })?;

        let serialized = toml::to_string_pretty(spec)
            .map_err(|err| CoreError::Persistence(format!("failed to serialize VM spec: {err}")))?;

        let config_path = vm_dir.join(VM_CONFIG_FILE);
        let temp_path = vm_dir.join("vm.toml.tmp");
        fs::write(&temp_path, serialized).map_err(|err| {
            CoreError::Persistence(format!(
                "failed to write temporary VM config '{}': {err}",
                temp_path.display()
            ))
        })?;

        fs::rename(&temp_path, &config_path).map_err(|err| {
            CoreError::Persistence(format!(
                "failed to commit VM config '{}': {err}",
                config_path.display()
            ))
        })?;

        Ok(())
    }

    fn delete_machine(&self, storage_dir: &Path, vm_id: &str) -> CoreResult<()> {
        Self::validate_vm_id(vm_id)?;
        let vm_dir = storage_dir.join(vm_id);
        if vm_dir.exists() {
            fs::remove_dir_all(&vm_dir).map_err(|err| {
                CoreError::Persistence(format!(
                    "failed to delete VM directory '{}': {err}",
                    vm_dir.display()
                ))
            })?;
        }
        Ok(())
    }
}
