use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use rustq_core::{
    AppSettings, PlatformProvider, QemuDetectionReport, QemuDetector, QemuInstallation, QemuSource,
    RuntimeInstallLocation,
};
use tracing::debug;

use crate::version::parse_qemu_version;

/// Abstraction for probing an executable's `--version` output so detection is fully unit-testable.
pub trait BinaryProber: Send + Sync {
    fn probe_version(&self, executable: &Path) -> Option<String>;
}

/// Real process-based prober that executes `<binary> --version`.
#[derive(Debug, Default)]
pub struct ProcessBinaryProber;

impl BinaryProber for ProcessBinaryProber {
    fn probe_version(&self, executable: &Path) -> Option<String> {
        let mut cmd = Command::new(executable);
        cmd.arg("--version");
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        let output = cmd.output().ok()?;
        if !output.status.success() {
            return None;
        }
        let stdout = String::from_utf8_lossy(&output.stdout);
        parse_qemu_version(&stdout)
    }
}

/// Multi-tier QEMU detector implementing the required priority order:
/// 1. Manually configured path
/// 2. Portable RustQ runtime directory
/// 3. Well-known OS installation directories
/// 4. Directories in `PATH`
pub struct DefaultQemuDetector {
    platform: Arc<dyn PlatformProvider>,
    prober: Arc<dyn BinaryProber>,
}

impl DefaultQemuDetector {
    pub fn new(platform: Arc<dyn PlatformProvider>) -> Self {
        Self {
            platform,
            prober: Arc::new(ProcessBinaryProber),
        }
    }

    pub fn with_prober(platform: Arc<dyn PlatformProvider>, prober: Arc<dyn BinaryProber>) -> Self {
        Self { platform, prober }
    }

    fn verify_candidate(&self, dir: &Path, source: QemuSource) -> Option<QemuInstallation> {
        let system_name = self.platform.executable_name("qemu-system-x86_64");
        let img_name = self.platform.executable_name("qemu-img");

        let system_x86_64 = dir.join(&system_name);
        let qemu_img = dir.join(&img_name);

        if !system_x86_64.is_file() || !qemu_img.is_file() {
            return None;
        }

        let sys_version = self.prober.probe_version(&system_x86_64)?;
        let _img_version = self.prober.probe_version(&qemu_img)?;

        Some(QemuInstallation {
            source,
            root_dir: dir.to_path_buf(),
            system_x86_64,
            qemu_img,
            version: sys_version,
        })
    }
}

impl QemuDetector for DefaultQemuDetector {
    fn detect(&self, settings: &AppSettings) -> QemuDetectionReport {
        let mut candidates: Vec<(QemuSource, PathBuf)> = Vec::new();

        // 1. Manual path
        if let Some(ref manual_dir) = settings.manual_qemu_path
            && !manual_dir.as_os_str().is_empty()
        {
            candidates.push((QemuSource::Manual, manual_dir.clone()));
        }

        // 2. Managed runtime directories (preferred location first, then fallback location)
        let preferred = settings.runtime_install_location;
        let secondary = match preferred {
            RuntimeInstallLocation::Persistent => RuntimeInstallLocation::Portable,
            RuntimeInstallLocation::Portable => RuntimeInstallLocation::Persistent,
        };
        for runtime_dir in [
            self.platform.runtime_dir_for(preferred),
            self.platform.runtime_dir_for(secondary),
            self.platform.directories().runtime_dir.clone(),
        ] {
            candidates.push((QemuSource::Portable, runtime_dir.clone()));
            candidates.push((QemuSource::Portable, runtime_dir.join("bin")));
        }

        // 3 & 4. Well-known OS paths and PATH (when auto-detection is enabled)
        if settings.auto_detect_qemu {
            for dir in self.platform.well_known_qemu_dirs() {
                candidates.push((QemuSource::WellKnownLocation, dir));
            }
            for dir in self.platform.system_path_dirs() {
                candidates.push((QemuSource::SystemPath, dir));
            }
        }

        let mut seen = HashSet::new();
        let mut searched_locations = Vec::new();

        for (source, dir) in candidates {
            if !seen.insert(dir.clone()) {
                continue;
            }
            searched_locations.push(dir.clone());
            debug!(?source, path = %dir.display(), "probing QEMU candidate directory");

            if let Some(installation) = self.verify_candidate(&dir, source) {
                return QemuDetectionReport::Found(installation);
            }
        }

        QemuDetectionReport::Missing { searched_locations }
    }
}
