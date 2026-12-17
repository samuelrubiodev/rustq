use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use rustq_compat::{FirmwareArtifact, FirmwareDeliveryBits, FirmwareMetaSource};
use rustq_core::Architecture;
use serde::Deserialize;

use crate::firmware::OvmfLocator;

#[derive(Debug, Deserialize)]
struct QemuFirmwareDescriptor {
    #[serde(default, rename = "interface-types")]
    interface_types: Vec<String>,
    mapping: QemuFirmwareMapping,
    #[serde(default)]
    targets: Vec<QemuFirmwareTarget>,
    #[serde(default)]
    features: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct QemuFirmwareMapping {
    device: String,
    #[serde(default)]
    executable: Option<QemuFirmwareFile>,
    #[serde(default, rename = "nvram-template")]
    nvram_template: Option<QemuFirmwareFile>,
    #[serde(default)]
    filename: Option<String>,
}

#[derive(Debug, Deserialize)]
struct QemuFirmwareFile {
    filename: String,
}

#[derive(Debug, Deserialize)]
struct QemuFirmwareTarget {
    architecture: String,
}

/// Discovers UEFI firmware artifacts from QEMU JSON descriptors (with portable relocation)
/// and supplements with `OvmfLocator` filename inference without duplicating paths.
pub fn discover_firmwares(qemu_root: Option<&Path>, arch: Architecture) -> Vec<FirmwareArtifact> {
    let mut artifacts = Vec::new();
    let mut seen_code_paths: BTreeSet<PathBuf> = BTreeSet::new();

    let mut descriptor_dirs: Vec<PathBuf> = Vec::new();
    if let Some(root) = qemu_root {
        descriptor_dirs.push(root.join("share").join("firmware"));
        descriptor_dirs.push(root.join("share").join("qemu").join("firmware"));
        if let Some(parent) = root.parent() {
            descriptor_dirs.push(parent.join("share").join("qemu").join("firmware"));
            descriptor_dirs.push(parent.join("share").join("firmware"));
        }
    }
    descriptor_dirs.push(PathBuf::from("/usr/share/qemu/firmware"));
    descriptor_dirs.push(PathBuf::from("/opt/homebrew/share/qemu/firmware"));
    descriptor_dirs.push(PathBuf::from("/usr/local/share/qemu/firmware"));

    for dir in descriptor_dirs {
        if !dir.is_dir() {
            continue;
        }
        let mut json_files: Vec<PathBuf> = match fs::read_dir(&dir) {
            Ok(entries) => entries
                .filter_map(|e| e.ok().map(|entry| entry.path()))
                .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("json"))
                .collect(),
            Err(_) => continue,
        };
        json_files.sort();

        for json_path in json_files {
            if let Some(artifact) = parse_firmware_json(&json_path, qemu_root, arch) {
                let key = canonical_or_owned(&artifact.code_path);
                if seen_code_paths.insert(key) {
                    artifacts.push(artifact);
                }
            }
        }
    }

    // Supplement with OvmfLocator filename inference only for paths not already discovered via JSON.
    for secure_boot in [true, false] {
        if let Some(found) = OvmfLocator::locate_for_security(qemu_root, arch, secure_boot) {
            let key = canonical_or_owned(&found.code_path);
            if !seen_code_paths.insert(key) {
                continue;
            }
            let file_name = found
                .code_path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("ovmf")
                .to_ascii_lowercase();
            let inferred_secboot = file_name.contains("secboot")
                || file_name.contains("secure")
                || file_name.contains(".ms.");
            let inferred_smm = inferred_secboot && arch == Architecture::X86_64;
            let enrolled_ms = found.vars_template_path.as_ref().is_some_and(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.to_ascii_lowercase().contains(".ms."))
            });
            let id = found
                .code_path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("ovmf")
                .to_string();

            artifacts.push(FirmwareArtifact {
                id,
                arch,
                code_path: found.code_path,
                vars_template_path: found.vars_template_path,
                secure_boot: inferred_secboot,
                requires_smm: inferred_smm,
                enrolled_ms_keys: enrolled_ms,
                delivery_modes: FirmwareDeliveryBits::SPLIT_PFLASH
                    .union(FirmwareDeliveryBits::COMBINED_BIOS),
                metadata_source: FirmwareMetaSource::FilenameInference,
            });
        }
    }

    artifacts
}

/// Parses a single QEMU firmware descriptor JSON file and relocates its binary paths if needed.
pub fn parse_firmware_json(
    json_path: &Path,
    qemu_root: Option<&Path>,
    requested_arch: Architecture,
) -> Option<FirmwareArtifact> {
    let raw = fs::read_to_string(json_path).ok()?;
    let desc: QemuFirmwareDescriptor = serde_json::from_str(&raw).ok()?;

    if !desc.interface_types.iter().any(|t| t == "uefi") {
        return None;
    }

    let expected_arch_str = match requested_arch {
        Architecture::X86_64 => "x86_64",
        Architecture::Aarch64 => "aarch64",
    };
    if !desc
        .targets
        .iter()
        .any(|t| t.architecture == expected_arch_str)
    {
        return None;
    }

    let json_dir = json_path.parent()?;
    let (raw_code, raw_vars, delivery_modes) = match desc.mapping.device.as_str() {
        "flash" => {
            let code = desc.mapping.executable.as_ref()?.filename.as_str();
            let vars = desc
                .mapping
                .nvram_template
                .as_ref()
                .map(|v| v.filename.as_str());
            (
                code,
                vars,
                FirmwareDeliveryBits::SPLIT_PFLASH.union(FirmwareDeliveryBits::COMBINED_BIOS),
            )
        }
        "memory" => {
            let code = desc.mapping.filename.as_deref().or_else(|| {
                desc.mapping
                    .executable
                    .as_ref()
                    .map(|e| e.filename.as_str())
            })?;
            (code, None, FirmwareDeliveryBits::COMBINED_BIOS)
        }
        _ => return None,
    };

    let code_path = relocate_firmware_path(raw_code, json_dir, qemu_root)?;
    let vars_template_path = raw_vars.and_then(|v| relocate_firmware_path(v, json_dir, qemu_root));

    let secure_boot = desc.features.iter().any(|f| f == "secure-boot");
    let requires_smm = desc.features.iter().any(|f| f == "requires-smm");
    let enrolled_ms_keys = desc.features.iter().any(|f| f == "enrolled-keys");

    let id = json_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("qemu-firmware")
        .to_string();

    Some(FirmwareArtifact {
        id,
        arch: requested_arch,
        code_path,
        vars_template_path,
        secure_boot,
        requires_smm,
        enrolled_ms_keys,
        delivery_modes,
        metadata_source: FirmwareMetaSource::QemuJsonDescriptor,
    })
}

/// Relocates a firmware path embedded in a QEMU JSON descriptor (e.g. `/mingw64/share/qemu/...`)
/// to a portable installation layout if the literal path does not exist on disk.
pub fn relocate_firmware_path(
    raw_path: &str,
    json_dir: &Path,
    qemu_root: Option<&Path>,
) -> Option<PathBuf> {
    let direct = PathBuf::from(raw_path);
    if direct.is_file() {
        return Some(direct);
    }

    // Extract basename robustly even for POSIX paths on Windows or vice versa.
    let file_name = raw_path
        .rsplit(['/', '\\'])
        .next()
        .filter(|s| !s.is_empty())?;

    let mut search_dirs: Vec<PathBuf> = Vec::new();
    if let Some(parent) = json_dir.parent() {
        search_dirs.push(parent.to_path_buf());
        search_dirs.push(parent.join("qemu"));
    }
    if let Some(root) = qemu_root {
        search_dirs.push(root.join("share").join("qemu"));
        search_dirs.push(root.join("share"));
        search_dirs.push(root.to_path_buf());
        if let Some(parent) = root.parent() {
            search_dirs.push(parent.join("share").join("qemu"));
            search_dirs.push(parent.join("share"));
        }
    }

    search_dirs
        .into_iter()
        .map(|d| d.join(file_name))
        .find(|p| p.is_file())
}

fn canonical_or_owned(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}
