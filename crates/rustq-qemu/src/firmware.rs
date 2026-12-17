use std::fs;
use std::path::{Path, PathBuf};

use rustq_core::{Architecture, CoreError, CoreResult, OvmfFirmwarePaths};

/// Discovers OVMF / EDK2 UEFI firmware images bundled with QEMU or installed on the host OS.
pub struct OvmfLocator;

impl OvmfLocator {
    /// Searches the QEMU installation directory and standard OS firmware directories for
    /// architecture-matching UEFI `CODE` and optional `VARS` template images.
    pub fn locate(qemu_root: Option<&Path>, arch: Architecture) -> Option<OvmfFirmwarePaths> {
        Self::locate_for_security(qemu_root, arch, false)
    }

    /// Searches for UEFI `CODE` and `VARS` images, preferring Secure Boot builds and
    /// pre-enrolled Microsoft/distro variable templates when `secure_boot` is enabled.
    pub fn locate_for_security(
        qemu_root: Option<&Path>,
        arch: Architecture,
        secure_boot: bool,
    ) -> Option<OvmfFirmwarePaths> {
        let mut candidate_dirs: Vec<PathBuf> = Vec::new();
        if let Some(root) = qemu_root {
            candidate_dirs.push(root.join("share"));
            candidate_dirs.push(root.join("share").join("qemu"));
            candidate_dirs.push(root.to_path_buf());
            // Handle Unix prefix layouts where binaries live in `<prefix>/bin` and firmware in `<prefix>/share/qemu`.
            if let Some(parent) = root.parent() {
                candidate_dirs.push(parent.join("share").join("qemu"));
                candidate_dirs.push(parent.join("share"));
            }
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
            PathBuf::from("/opt/local/share/qemu"),
        ]);

        let (code_names, vars_names): (&[&str], &[&str]) = match (arch, secure_boot) {
            (Architecture::X86_64, true) => (
                &[
                    "edk2-x86_64-secure-code.fd",
                    "OVMF_CODE_4M.secboot.fd",
                    "OVMF_CODE.secboot.fd",
                    "OVMF_CODE_4M.ms.fd",
                    "OVMF_CODE.ms.fd",
                ],
                &[
                    "OVMF_VARS_4M.ms.fd",
                    "OVMF_VARS.ms.fd",
                    "OVMF_VARS_4M.secboot.fd",
                    "OVMF_VARS.secboot.fd",
                    "edk2-i386-vars.fd",
                    "OVMF_VARS_4M.fd",
                    "OVMF_VARS.fd",
                    "OVMF_VARS.4m.fd",
                ],
            ),
            (Architecture::X86_64, false) => (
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
            (Architecture::Aarch64, true) => (
                &[
                    "AAVMF_CODE.ms.fd",
                    "AAVMF_CODE.secboot.fd",
                    "edk2-aarch64-code.fd",
                    "AAVMF_CODE.fd",
                    "QEMU_EFI.fd",
                ],
                &[
                    "AAVMF_VARS.ms.fd",
                    "AAVMF_VARS.secboot.fd",
                    "edk2-arm-vars.fd",
                    "AAVMF_VARS.fd",
                ],
            ),
            (Architecture::Aarch64, false) => (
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

    /// Returns the per-VM writable NVRAM path (`ovmf-vars.fd` or `ovmf-secboot-vars.fd`).
    pub fn vm_nvram_path(vm_dir: &Path, secure_boot: bool) -> PathBuf {
        if secure_boot {
            vm_dir.join("ovmf-secboot-vars.fd")
        } else {
            vm_dir.join("ovmf-vars.fd")
        }
    }

    /// Ensures a writable per-VM NVRAM file (`ovmf-vars.fd`) exists inside `vm_dir` by copying
    /// the read-only `vars_template` once.
    pub fn prepare_vm_nvram(vm_dir: &Path, vars_template: &Path) -> CoreResult<PathBuf> {
        Self::prepare_vm_nvram_for_security(vm_dir, vars_template, false)
    }

    /// Ensures a writable per-VM NVRAM file exists inside `vm_dir`, isolating Secure Boot
    /// variable stores from standard UEFI variable stores.
    pub fn prepare_vm_nvram_for_security(
        vm_dir: &Path,
        vars_template: &Path,
        secure_boot: bool,
    ) -> CoreResult<PathBuf> {
        let nvram_path = Self::vm_nvram_path(vm_dir, secure_boot);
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
        Self::whpx_combined_bios_path_for_security(vm_dir, false)
    }

    /// Returns the per-VM combined WHPX UEFI firmware path (`ovmf-whpx.fd` or `ovmf-whpx-secboot.fd`).
    pub fn whpx_combined_bios_path_for_security(vm_dir: &Path, secure_boot: bool) -> PathBuf {
        if secure_boot {
            vm_dir.join("ovmf-whpx-secboot.fd")
        } else {
            vm_dir.join("ovmf-whpx.fd")
        }
    }

    /// Builds a single combined UEFI firmware image (`vars` + `code`) for WHPX `-bios` boot.
    pub fn prepare_whpx_combined_bios(
        vm_dir: &Path,
        code_path: &Path,
        vars_template: Option<&Path>,
    ) -> CoreResult<PathBuf> {
        Self::prepare_whpx_combined_bios_for_security(vm_dir, code_path, vars_template, false)
    }

    /// Builds a single combined UEFI firmware image (`vars` + `code`) for WHPX `-bios` boot,
    /// isolating standard and Secure Boot combined images.
    ///
    /// Windows Hypervisor Platform (WHPX) hangs or faults on split `if=pflash` MMIO drives;
    /// concatenating the EDK2 `VARS` and `CODE` images into one `.fd` file and booting via
    /// `-bios` avoids the TianoCore hang while preserving UEFI boot compatibility.
    pub fn prepare_whpx_combined_bios_for_security(
        vm_dir: &Path,
        code_path: &Path,
        vars_template: Option<&Path>,
        secure_boot: bool,
    ) -> CoreResult<PathBuf> {
        let Some(vars_path) = vars_template else {
            return Ok(code_path.to_path_buf());
        };

        let combined_path = Self::whpx_combined_bios_path_for_security(vm_dir, secure_boot);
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
