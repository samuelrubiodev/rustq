use rustq_core::{CoreError, CoreResult};
use serde::{Deserialize, Serialize};

/// Official GitHub Release channel URL for fetching updated portable QEMU runtime manifests
/// without requiring a new RustQ application release.
pub const REMOTE_MANIFEST_URL: &str =
    "https://github.com/samuelrubiodev/rustq/releases/download/runtime-qemu/runtime-manifest.toml";

/// Embedded version manifest pinning supported QEMU portable runtime builds across all platforms.
pub const DEFAULT_MANIFEST_TOML: &str = r#"
schema_version = 1

[[artifacts]]
platform_id = "windows-x86_64"
version = "9.2.0"
source_name = "RustQ Portable Runtime Channel (Windows x64)"
download_url = "https://github.com/samuelrubiodev/rustq/releases/download/runtime-qemu/qemu-9.2.0-windows-x86_64-portable.zip"
sha256 = "0000000000000000000000000000000000000000000000000000000000000000"
archive_size_bytes = 0
expected_binaries = ["qemu-system-x86_64.exe", "qemu-img.exe"]
published = false

[[artifacts]]
platform_id = "linux-x86_64"
version = "9.2.0"
source_name = "RustQ Portable Runtime Channel (Linux x64)"
download_url = "https://github.com/samuelrubiodev/rustq/releases/download/runtime-qemu/qemu-9.2.0-linux-x86_64-portable.zip"
sha256 = "0000000000000000000000000000000000000000000000000000000000000000"
archive_size_bytes = 0
expected_binaries = ["qemu-system-x86_64", "qemu-img"]
published = false

[[artifacts]]
platform_id = "linux-aarch64"
version = "9.2.0"
source_name = "RustQ Portable Runtime Channel (Linux ARM64)"
download_url = "https://github.com/samuelrubiodev/rustq/releases/download/runtime-qemu/qemu-9.2.0-linux-aarch64-portable.zip"
sha256 = "0000000000000000000000000000000000000000000000000000000000000000"
archive_size_bytes = 0
expected_binaries = ["qemu-system-aarch64", "qemu-img"]
published = false

[[artifacts]]
platform_id = "macos-aarch64"
version = "9.2.0"
source_name = "RustQ Portable Runtime Channel (macOS Apple Silicon)"
download_url = "https://github.com/samuelrubiodev/rustq/releases/download/runtime-qemu/qemu-9.2.0-macos-aarch64-portable.zip"
sha256 = "0000000000000000000000000000000000000000000000000000000000000000"
archive_size_bytes = 0
expected_binaries = ["qemu-system-aarch64", "qemu-img"]
published = false

[[artifacts]]
platform_id = "macos-x86_64"
version = "9.2.0"
source_name = "RustQ Portable Runtime Channel (macOS Intel x64)"
download_url = "https://github.com/samuelrubiodev/rustq/releases/download/runtime-qemu/qemu-9.2.0-macos-x86_64-portable.zip"
sha256 = "0000000000000000000000000000000000000000000000000000000000000000"
archive_size_bytes = 0
expected_binaries = ["qemu-system-x86_64", "qemu-img"]
published = false
"#;

/// Parsed version manifest for managed portable QEMU runtimes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimeManifest {
    pub schema_version: u32,
    pub artifacts: Vec<ManifestArtifact>,
}

/// A single platform-specific pinned QEMU runtime archive entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestArtifact {
    pub platform_id: String,
    pub version: String,
    pub source_name: String,
    pub download_url: String,
    pub sha256: String,
    pub archive_size_bytes: u64,
    pub expected_binaries: Vec<String>,
    /// Indicates whether a signed/hashed portable ZIP artifact is currently published at `download_url`.
    #[serde(default)]
    pub published: bool,
}

impl RuntimeManifest {
    pub fn from_toml(raw: &str) -> CoreResult<Self> {
        let manifest: Self = toml::from_str(raw)
            .map_err(|err| CoreError::Runtime(format!("invalid runtime manifest: {err}")))?;
        if manifest.schema_version != 1 {
            return Err(CoreError::Runtime(format!(
                "unsupported runtime manifest schema version: {}",
                manifest.schema_version
            )));
        }
        Ok(manifest)
    }

    pub fn bundled() -> CoreResult<Self> {
        Self::from_toml(DEFAULT_MANIFEST_TOML)
    }

    pub fn for_platform(&self, platform_id: &str) -> Option<&ManifestArtifact> {
        self.artifacts
            .iter()
            .find(|artifact| artifact.platform_id == platform_id)
    }
}

/// Returns the canonical manifest platform identifier for the current compilation target.
pub fn current_platform_id() -> String {
    format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH)
}
