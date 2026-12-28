use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use rustq_core::{CoreError, CoreResult};

/// Discovers a `swtpm` binary on the host machine or inside the QEMU installation directory.
pub struct SwtpmLocator;

impl SwtpmLocator {
    /// Searches the QEMU root directory, well-known OS binary directories, and `PATH`
    /// for a usable `swtpm` executable.
    pub fn locate(
        qemu_root: Option<&Path>,
        well_known_dirs: &[PathBuf],
        path_dirs: &[PathBuf],
        executable_name: &str,
    ) -> Option<PathBuf> {
        let mut candidates: Vec<PathBuf> = Vec::new();
        if let Some(root) = qemu_root {
            candidates.push(root.join(executable_name));
            candidates.push(root.join("bin").join(executable_name));
        }
        for dir in well_known_dirs {
            candidates.push(dir.join(executable_name));
        }
        for dir in path_dirs {
            candidates.push(dir.join(executable_name));
        }
        candidates.into_iter().find(|p| p.is_file())
    }

    /// Returns the per-VM TPM 2.0 persistent state directory (`<vm_dir>/tpm2`).
    pub fn vm_state_dir(vm_dir: &Path) -> PathBuf {
        vm_dir.join("tpm2")
    }

    /// Returns the per-VM `swtpm` Unix control socket path (`<vm_dir>/tpm2/swtpm.sock`).
    pub fn vm_socket_path(vm_dir: &Path) -> PathBuf {
        Self::vm_state_dir(vm_dir).join("swtpm.sock")
    }
}

/// Managed `swtpm` TPM 2.0 emulator child process tied to a running QEMU VM.
pub struct SwtpmProcess {
    child: Child,
    socket_path: PathBuf,
}

impl SwtpmProcess {
    /// Builds deterministic `swtpm socket` arguments for TPM 2.0 emulation.
    pub fn build_args(state_dir: &Path, socket_path: &Path) -> Vec<String> {
        vec![
            "socket".to_string(),
            "--tpm2".to_string(),
            "--tpmstate".to_string(),
            format!("dir={}", state_dir.display()),
            "--ctrl".to_string(),
            format!("type=unixio,path={}", socket_path.display()),
            "--log".to_string(),
            "level=20".to_string(),
        ]
    }

    /// Launches `swtpm` for `vm_dir` and waits briefly for the control socket to appear.
    pub fn spawn(swtpm_bin: &Path, vm_dir: &Path) -> CoreResult<Self> {
        let state_dir = SwtpmLocator::vm_state_dir(vm_dir);
        let socket_path = SwtpmLocator::vm_socket_path(vm_dir);

        fs::create_dir_all(&state_dir).map_err(|err| {
            CoreError::Qemu(format!(
                "failed to create TPM 2.0 state directory '{}': {err}",
                state_dir.display()
            ))
        })?;

        if socket_path.exists() {
            let _ = fs::remove_file(&socket_path);
        }

        let args = Self::build_args(&state_dir, &socket_path);
        let mut cmd = Command::new(swtpm_bin);
        cmd.args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = cmd.spawn().map_err(|err| {
            CoreError::Qemu(format!(
                "failed to launch swtpm TPM 2.0 emulator '{}': {err}",
                swtpm_bin.display()
            ))
        })?;

        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline {
            if socket_path.exists() {
                return Ok(Self { child, socket_path });
            }
            if let Ok(Some(status)) = child.try_wait() {
                return Err(CoreError::Qemu(format!(
                    "swtpm exited prematurely with status {status} before creating '{}'",
                    socket_path.display()
                )));
            }
            std::thread::sleep(Duration::from_millis(40));
        }

        let _ = child.kill();
        let _ = child.wait();
        Err(CoreError::Qemu(format!(
            "timed out waiting for swtpm control socket '{}'",
            socket_path.display()
        )))
    }

    pub fn socket_path(&self) -> &Path {
        &self.socket_path
    }

    /// Terminates the managed `swtpm` daemon and removes its socket file.
    pub fn stop(&mut self) {
        if let Ok(None) = self.child.try_wait() {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
        if self.socket_path.exists() {
            let _ = fs::remove_file(&self.socket_path);
        }
    }
}

impl Drop for SwtpmProcess {
    fn drop(&mut self) {
        self.stop();
    }
}
