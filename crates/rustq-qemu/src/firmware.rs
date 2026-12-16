use std::fs;
use std::path::{Path, PathBuf};

use rustq_core::{Architecture, CoreError, CoreResult, OvmfFirmwarePaths};

/// Discovers OVMF / EDK2 UEFI firmware images bundled with QEMU or installed on the host OS.
pub struct OvmfLocator;

impl OvmfLocator {
    /// Searches the QEMU installation directory and standard OS firmware directories for
    /// architecture-matching UEFI `CODE` and optional `VARS` template images.
    pub fn locate(qemu_root: Option<&Path>, arch: Architecture) -> Option<OvmfFirmwarePaths> {
        let mut candidate_dirs: Vec<PathBuf> = Vec::new();
        if let Some(root) = qemu_root {
            candidate_dirs.push(root.join("share"));
            candidate_dirs.push(root.join("share").join("qemu"));
            candidate_dirs.push(root.to_path_buf());
        }

        // Standard Linux and macOS firmware paths.
        candidate_dirs.extend([
            PathBuf::from("/usr/share/OVMF"),
            PathBuf::from("/usr/share/edk2/x64"),
            PathBuf::from("/usr/share/edk2/ovmf"),
            PathBuf::from("/usr/share/edk2-ovmf/x64"),
            PathBuf::from("/usr/share/qemu"),
            PathBuf::from("/usr/share/AAVMF"),
            PathBuf::from("/usr/share/qemu-efi-aarch64"),
            PathBuf::from("/opt/homebrew/share/qemu"),
            PathBuf::from("/usr/local/share/qemu"),
        ]);

        let (code_names, vars_names): (&[&str], &[&str]) = match arch {
            Architecture::X86_64 => (
                &[
                    "edk2-x86_64-code.fd",
                    "OVMF_CODE_4M.fd",
                    "OVMF_CODE.fd",
                    "OVMF_CODE.4m.fd",
                ],
                &[
                    "edk2-i386-vars.fd",
                    "OVMF_VARS_4M.fd",
                    "OVMF_VARS.fd",
                    "OVMF_VARS.4m.fd",
                ],
            ),
            Architecture::Aarch64 => (
                &["edk2-aarch64-code.fd", "AAVMF_CODE.fd", "QEMU_EFI.fd"],
                &["edk2-arm-vars.fd", "AAVMF_VARS.fd"],
            ),
        };

        for dir in candidate_dirs {
            if !dir.is_dir() {
                continue;
            }
            if let Some(code_path) = code_names
                .iter()
                .map(|name| dir.join(name))
                .find(|p| p.is_file())
            {
                let vars_template_path = vars_names
                    .iter()
                    .map(|name| dir.join(name))
                    .find(|p| p.is_file());

                return Some(OvmfFirmwarePaths {
                    code_path,
                    vars_template_path,
                });
            }
        }

        None
    }

    /// Ensures a writable per-VM NVRAM file (`ovmf-vars.fd`) exists inside `vm_dir` by copying
    /// the read-only `vars_template` once.
    pub fn prepare_vm_nvram(vm_dir: &Path, vars_template: &Path) -> CoreResult<PathBuf> {
        let nvram_path = vm_dir.join("ovmf-vars.fd");
        if nvram_path.is_file() {
            return Ok(nvram_path);
        }
        if let Some(parent) = nvram_path.parent() {
            fs::create_dir_all(parent).map_err(|err| {
                CoreError::Qemu(format!(
                    "failed to create directory '{}' for UEFI NVRAM: {err}",
                    parent.display()
                ))
            })?;
        }
        fs::copy(vars_template, &nvram_path).map_err(|err| {
            CoreError::Qemu(format!(
                "failed to copy UEFI NVRAM template '{}' to '{}': {err}",
                vars_template.display(),
                nvram_path.display()
            ))
        })?;
        Ok(nvram_path)
    }

    /// Returns the per-VM path for the combined UEFI firmware image used under WHPX (`-bios`).
    pub fn whpx_combined_bios_path(vm_dir: &Path) -> PathBuf {
        vm_dir.join("ovmf-whpx.fd")
    }

    /// Builds a single combined UEFI firmware image (`vars` + `code`) for WHPX `-bios` boot.
    ///
    /// Windows Hypervisor Platform (WHPX) hangs or faults on split `if=pflash` MMIO drives;
    /// concatenating the EDK2 `VARS` and `CODE` images into one `.fd` file and booting via
    /// `-bios` avoids the TianoCore hang while preserving UEFI boot compatibility.
    pub fn prepare_whpx_combined_bios(
        vm_dir: &Path,
        code_path: &Path,
        vars_template: Option<&Path>,
    ) -> CoreResult<PathBuf> {
        let Some(vars_path) = vars_template else {
            return Ok(code_path.to_path_buf());
        };

        let combined_path = Self::whpx_combined_bios_path(vm_dir);
        if combined_path.is_file()
            && fs::metadata(&combined_path)
                .map(|meta| meta.len() > 0)
                .unwrap_or(false)
        {
            return Ok(combined_path);
        }

        if let Some(parent) = combined_path.parent() {
            fs::create_dir_all(parent).map_err(|err| {
                CoreError::Qemu(format!(
                    "failed to create directory '{}' for WHPX UEFI image: {err}",
                    parent.display()
                ))
            })?;
        }

        let vars_bytes = fs::read(vars_path).map_err(|err| {
            CoreError::Qemu(format!(
                "failed to read UEFI NVRAM template '{}': {err}",
                vars_path.display()
            ))
        })?;
        let code_bytes = fs::read(code_path).map_err(|err| {
            CoreError::Qemu(format!(
                "failed to read UEFI code firmware '{}': {err}",
                code_path.display()
            ))
        })?;

        let mut combined = Vec::with_capacity(vars_bytes.len() + code_bytes.len());
        combined.extend_from_slice(&vars_bytes);
        combined.extend_from_slice(&code_bytes);

        fs::write(&combined_path, combined).map_err(|err| {
            CoreError::Qemu(format!(
                "failed to write combined WHPX UEFI firmware '{}': {err}",
                combined_path.display()
            ))
        })?;

        Ok(combined_path)
    }
}
