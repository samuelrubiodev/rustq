use std::path::{Path, PathBuf};
use std::process::Stdio;

use rustq_core::{AcceleratorKind, CoreError, CoreResult};

#[cfg(target_os = "windows")]
pub fn executable_name(stem: &str) -> String {
    if stem.ends_with(".exe") {
        stem.to_string()
    } else {
        format!("{stem}.exe")
    }
}

#[cfg(not(target_os = "windows"))]
pub fn executable_name(stem: &str) -> String {
    stem.to_string()
}

#[cfg(target_os = "windows")]
pub fn well_known_qemu_dirs() -> Vec<PathBuf> {
    let mut dirs = vec![
        PathBuf::from(r"C:\Program Files\qemu"),
        PathBuf::from(r"C:\Program Files (x86)\qemu"),
        PathBuf::from(r"C:\msys64\ucrt64\bin"),
        PathBuf::from(r"C:\msys64\mingw64\bin"),
    ];

    if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
        dirs.push(PathBuf::from(&local_app_data).join("Programs").join("qemu"));
    }
    if let Ok(user_profile) = std::env::var("USERPROFILE") {
        dirs.push(
            PathBuf::from(&user_profile)
                .join("scoop")
                .join("apps")
                .join("qemu")
                .join("current"),
        );
    }

    dirs
}

#[cfg(target_os = "linux")]
pub fn well_known_qemu_dirs() -> Vec<PathBuf> {
    vec![
        PathBuf::from("/usr/bin"),
        PathBuf::from("/usr/local/bin"),
        PathBuf::from("/opt/qemu/bin"),
        PathBuf::from("/usr/libexec"),
    ]
}

#[cfg(target_os = "macos")]
pub fn well_known_qemu_dirs() -> Vec<PathBuf> {
    vec![
        PathBuf::from("/opt/homebrew/bin"),
        PathBuf::from("/usr/local/bin"),
        PathBuf::from("/opt/local/bin"),
    ]
}

#[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
pub fn well_known_qemu_dirs() -> Vec<PathBuf> {
    Vec::new()
}

#[cfg(target_os = "windows")]
pub fn available_accelerators() -> Vec<AcceleratorKind> {
    vec![
        AcceleratorKind::Auto,
        AcceleratorKind::Whpx,
        AcceleratorKind::Tcg,
    ]
}

#[cfg(target_os = "linux")]
fn kvm_is_accessible() -> bool {
    std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open("/dev/kvm")
        .is_ok()
}

#[cfg(target_os = "linux")]
pub fn available_accelerators() -> Vec<AcceleratorKind> {
    let mut list = vec![AcceleratorKind::Auto];
    if kvm_is_accessible() {
        list.push(AcceleratorKind::Kvm);
    }
    list.push(AcceleratorKind::Tcg);
    list
}

#[cfg(target_os = "macos")]
fn macos_hvf_supported() -> bool {
    std::process::Command::new("sysctl")
        .args(["-n", "kern.hv_support"])
        .output()
        .ok()
        .is_some_and(|out| {
            out.status.success() && String::from_utf8_lossy(&out.stdout).trim() == "1"
        })
}

#[cfg(target_os = "macos")]
pub fn available_accelerators() -> Vec<AcceleratorKind> {
    let mut list = vec![AcceleratorKind::Auto];
    if macos_hvf_supported() {
        list.push(AcceleratorKind::Hvf);
    }
    list.push(AcceleratorKind::Tcg);
    list
}

#[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
pub fn available_accelerators() -> Vec<AcceleratorKind> {
    vec![AcceleratorKind::Auto, AcceleratorKind::Tcg]
}

#[cfg(target_os = "linux")]
pub fn hypervisor_note() -> Option<String> {
    let kvm = std::path::Path::new("/dev/kvm");
    if kvm.exists() {
        if !kvm_is_accessible() {
            return Some(
                "KVM device /dev/kvm exists but lacks read/write permissions for this user. Run: sudo usermod -aG kvm $USER (then log out and back in) to enable hardware acceleration."
                    .to_string(),
            );
        }
        None
    } else {
        Some(
            "/dev/kvm was not found. Enable Intel VT-x / AMD-V in BIOS/UEFI or load the kvm kernel module; falling back to software emulation (TCG)."
                .to_string(),
        )
    }
}

#[cfg(target_os = "macos")]
pub fn hypervisor_note() -> Option<String> {
    if !macos_hvf_supported() {
        Some(
            "macOS Hypervisor.framework (HVF) is not available on this host. Falling back to software emulation (TCG)."
                .to_string(),
        )
    } else {
        None
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
pub fn hypervisor_note() -> Option<String> {
    None
}

pub fn os_display_name() -> String {
    match std::env::consts::OS {
        "windows" => "Windows".to_string(),
        "linux" => "Linux".to_string(),
        "macos" => "macOS".to_string(),
        other => other.to_string(),
    }
}

#[cfg(target_os = "windows")]
pub fn total_memory_mib() -> Option<u64> {
    use std::os::windows::process::CommandExt;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let output = std::process::Command::new("powershell")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "(Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let bytes: u64 = String::from_utf8_lossy(&output.stdout)
        .trim()
        .parse()
        .ok()?;
    (bytes > 0).then_some(bytes / (1024 * 1024))
}

#[cfg(target_os = "linux")]
pub fn total_memory_mib() -> Option<u64> {
    let content = std::fs::read_to_string("/proc/meminfo").ok()?;
    for line in content.lines() {
        if let Some(rest) = line.strip_prefix("MemTotal:") {
            let kb: u64 = rest.split_whitespace().next()?.parse().ok()?;
            return Some(kb / 1024);
        }
    }
    None
}

#[cfg(target_os = "macos")]
pub fn total_memory_mib() -> Option<u64> {
    let output = std::process::Command::new("sysctl")
        .args(["-n", "hw.memsize"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let bytes: u64 = String::from_utf8_lossy(&output.stdout)
        .trim()
        .parse()
        .ok()?;
    Some(bytes / (1024 * 1024))
}

#[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
pub fn total_memory_mib() -> Option<u64> {
    None
}

/// Extracts a `REG_SZ` string value from `reg query` output.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn parse_reg_query_sz(stdout: &str) -> Option<String> {
    for line in stdout.lines() {
        if let Some((_, val)) = line.split_once("REG_SZ") {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

#[cfg(target_os = "windows")]
pub fn host_cpu_model() -> Option<String> {
    use std::os::windows::process::CommandExt;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    if let Ok(output) = std::process::Command::new("reg")
        .args([
            "query",
            r"HKLM\HARDWARE\DESCRIPTION\System\CentralProcessor\0",
            "/v",
            "ProcessorNameString",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        && output.status.success()
        && let Some(name) = parse_reg_query_sz(&String::from_utf8_lossy(&output.stdout))
    {
        return Some(name);
    }
    std::env::var("PROCESSOR_IDENTIFIER")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

#[cfg(target_os = "linux")]
pub fn host_cpu_model() -> Option<String> {
    let content = std::fs::read_to_string("/proc/cpuinfo").ok()?;
    for line in content.lines() {
        if let Some(rest) = line.strip_prefix("model name")
            && let Some((_, val)) = rest.split_once(':')
        {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

#[cfg(target_os = "macos")]
pub fn host_cpu_model() -> Option<String> {
    let output = std::process::Command::new("sysctl")
        .args(["-n", "machdep.cpu.brand_string"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let name = String::from_utf8_lossy(&output.stdout).trim().to_string();
    (!name.is_empty()).then_some(name)
}

#[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
pub fn host_cpu_model() -> Option<String> {
    None
}

pub(crate) fn resolve_folder_target(path: &Path) -> PathBuf {
    if path.is_dir() {
        path.to_path_buf()
    } else {
        path.parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| path.to_path_buf())
    }
}

/// Opens a directory (or the parent directory of a file path) in the host OS file manager
/// (Explorer on Windows, Finder on macOS, `xdg-open` on Linux/Unix).
pub fn open_in_file_manager(path: &Path) -> CoreResult<()> {
    let target = resolve_folder_target(path);
    if !target.exists() {
        return Err(CoreError::Platform(format!(
            "folder does not exist: {}",
            target.display()
        )));
    }

    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer")
            .arg(&target)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|err| CoreError::Platform(format!("failed to open Explorer: {err}")))?;
        Ok(())
    }

    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(&target)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|err| CoreError::Platform(format!("failed to open Finder: {err}")))?;
        Ok(())
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::process::Command::new("xdg-open")
            .arg(&target)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|err| {
                CoreError::Platform(format!("failed to open file manager (xdg-open): {err}"))
            })?;
        Ok(())
    }

    #[cfg(not(any(target_os = "windows", unix)))]
    {
        Err(CoreError::Platform(
            "opening file manager is not supported on this platform".into(),
        ))
    }
}

/// Validates that an external URL uses `https://`, specifies a non-empty host,
/// and contains no control or whitespace characters.
pub(crate) fn validate_https_url(url: &str) -> CoreResult<&str> {
    if url.is_empty() {
        return Err(CoreError::Platform("external URL must not be empty".into()));
    }
    if url.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err(CoreError::Platform(
            "external URL must not contain control or whitespace characters".into(),
        ));
    }
    let Some(rest) = url.strip_prefix("https://") else {
        return Err(CoreError::Platform(
            "only https:// URLs can be opened externally".into(),
        ));
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if host.is_empty() {
        return Err(CoreError::Platform(
            "external URL must include a host".into(),
        ));
    }
    Ok(url)
}

/// Opens a validated `https://` URL in the host OS default web browser.
pub fn open_external_url(url: &str) -> CoreResult<()> {
    let validated = validate_https_url(url)?;

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;

        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        // Invoke rundll32 directly without a shell so URL characters such as `&` are passed safely.
        std::process::Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", validated])
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|err| CoreError::Platform(format!("failed to open external URL: {err}")))?;
        Ok(())
    }

    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(validated)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|err| CoreError::Platform(format!("failed to open external URL: {err}")))?;
        Ok(())
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::process::Command::new("xdg-open")
            .arg(validated)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|err| {
                CoreError::Platform(format!("failed to open external URL (xdg-open): {err}"))
            })?;
        Ok(())
    }

    #[cfg(not(any(target_os = "windows", unix)))]
    {
        let _ = validated;
        Err(CoreError::Platform(
            "opening external URLs is not supported on this platform".into(),
        ))
    }
}

/// Encodes a PowerShell script as UTF-16LE Base64 for `-EncodedCommand`.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn encode_powershell_utf16le_base64(script: &str) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut bytes = Vec::with_capacity(script.len() * 2);
    for unit in script.encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }

    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0];
        let b1 = *chunk.get(1).unwrap_or(&0);
        let b2 = *chunk.get(2).unwrap_or(&0);
        out.push(TABLE[(b0 >> 2) as usize] as char);
        out.push(TABLE[(((b0 & 0x03) << 4) | (b1 >> 4)) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[(((b1 & 0x0F) << 2) | (b2 >> 6)) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(b2 & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

/// Builds the PowerShell focus script for Windows using `AttachThreadInput`,
/// `ShowWindow`, `BringWindowToTop`, a `TOPMOST -> NOTOPMOST` pulse, and `SetForegroundWindow`
/// so Windows 10/11 foreground lock restrictions do not block activation.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn build_windows_focus_script(pid: u32) -> String {
    format!(
        r#"$p = Get-Process -Id {pid} -ErrorAction Stop
$h = $p.MainWindowHandle
$focused = $false
if ($h -ne [IntPtr]::Zero) {{
    Add-Type -Namespace RustQ -Name Win32 -MemberDefinition @'
[DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
[DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint lpdwProcessId);
[DllImport("user32.dll")] public static extern bool AttachThreadInput(uint idAttach, uint idAttachTo, bool fAttach);
[DllImport("user32.dll")] public static extern bool IsIconic(IntPtr hWnd);
[DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hWnd, int nCmdShow);
[DllImport("user32.dll")] public static extern bool BringWindowToTop(IntPtr hWnd);
[DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr hWnd, IntPtr hWndInsertAfter, int X, int Y, int cx, int cy, uint uFlags);
[DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
[DllImport("kernel32.dll")] public static extern uint GetCurrentThreadId();
'@
    $fg = [RustQ.Win32]::GetForegroundWindow()
    [uint32]$fgPid = 0
    [uint32]$targetPid = 0
    $fgTid = if ($fg -ne [IntPtr]::Zero) {{ [RustQ.Win32]::GetWindowThreadProcessId($fg, [ref]$fgPid) }} else {{ [uint32]0 }}
    $targetTid = [RustQ.Win32]::GetWindowThreadProcessId($h, [ref]$targetPid)
    $curTid = [RustQ.Win32]::GetCurrentThreadId()
    $attachedFg = $false
    $attachedCur = $false
    try {{
        if ($fgTid -ne 0 -and $fgTid -ne $targetTid) {{
            $attachedFg = [RustQ.Win32]::AttachThreadInput($fgTid, $targetTid, $true)
        }}
        if ($curTid -ne 0 -and $curTid -ne $targetTid -and $curTid -ne $fgTid) {{
            $attachedCur = [RustQ.Win32]::AttachThreadInput($curTid, $targetTid, $true)
        }}
        if ([RustQ.Win32]::IsIconic($h)) {{
            [void][RustQ.Win32]::ShowWindow($h, 9)
        }}
        [void][RustQ.Win32]::BringWindowToTop($h)
        $swpFlags = [uint32]0x0043
        [void][RustQ.Win32]::SetWindowPos($h, [IntPtr](-1), 0, 0, 0, 0, $swpFlags)
        [void][RustQ.Win32]::SetWindowPos($h, [IntPtr](-2), 0, 0, 0, 0, $swpFlags)
        $focused = [RustQ.Win32]::SetForegroundWindow($h)
    }} finally {{
        if ($attachedCur) {{
            [void][RustQ.Win32]::AttachThreadInput($curTid, $targetTid, $false)
        }}
        if ($attachedFg) {{
            [void][RustQ.Win32]::AttachThreadInput($fgTid, $targetTid, $false)
        }}
    }}
}}
if (-not $focused) {{
    $shell = New-Object -ComObject WScript.Shell
    $focused = $shell.AppActivate({pid})
}}
if (-not $focused) {{ exit 1 }}"#
    )
}

/// Restores (if minimized) and brings to the foreground the native window owned by `pid`.
///
/// Uses safe OS subprocess helpers so the crate remains 100% `#![forbid(unsafe_code)]`.
pub fn focus_window_by_pid(pid: u32) -> CoreResult<()> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;

        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let script = build_windows_focus_script(pid);
        let encoded = encode_powershell_utf16le_base64(&script);

        let output = std::process::Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-WindowStyle",
                "Hidden",
                "-EncodedCommand",
                &encoded,
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|err| {
                CoreError::Platform(format!(
                    "failed to invoke PowerShell to focus window (pid {pid}): {err}"
                ))
            })?;

        if output.status.success() {
            Ok(())
        } else {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            let detail = if stderr.is_empty() {
                format!("exit status {}", output.status)
            } else {
                stderr
            };
            Err(CoreError::Platform(format!(
                "could not focus window for process {pid}: {detail}"
            )))
        }
    }

    #[cfg(target_os = "macos")]
    {
        let script = format!(
            "tell application \"System Events\" to set frontmost of first process whose unix id is {pid} to true"
        );
        let output = std::process::Command::new("osascript")
            .args(["-e", &script])
            .output()
            .map_err(|err| {
                CoreError::Platform(format!(
                    "failed to invoke osascript to focus window (pid {pid}): {err}"
                ))
            })?;

        if output.status.success() {
            Ok(())
        } else {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            let detail = if stderr.is_empty() {
                format!("exit status {}", output.status)
            } else {
                stderr
            };
            Err(CoreError::Platform(format!(
                "could not focus window for process {pid}: {detail}"
            )))
        }
    }

    #[cfg(target_os = "linux")]
    {
        let pid_str = pid.to_string();
        let output = std::process::Command::new("xdotool")
            .args(["search", "--pid", &pid_str, "windowactivate"])
            .output()
            .map_err(|err| {
                CoreError::Platform(format!(
                    "could not focus window for process {pid}: xdotool is unavailable ({err}). On Wayland or minimal environments, switch to the QEMU window manually."
                ))
            })?;

        if output.status.success() {
            Ok(())
        } else {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            let detail = if stderr.is_empty() {
                format!("exit status {}", output.status)
            } else {
                stderr
            };
            Err(CoreError::Platform(format!(
                "could not focus window for process {pid} via xdotool ({detail}). Under Wayland, window activation may be restricted by the compositor."
            )))
        }
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        Err(CoreError::Platform(format!(
            "focusing external window (pid {pid}) is not supported on this platform"
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::{
        build_windows_focus_script, encode_powershell_utf16le_base64, focus_window_by_pid,
        open_external_url, open_in_file_manager, parse_reg_query_sz, resolve_folder_target,
        validate_https_url,
    };

    #[test]
    fn parses_windows_reg_query_processor_name() {
        let sample = "\r\nHKEY_LOCAL_MACHINE\\HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0\r\n    ProcessorNameString    REG_SZ    13th Gen Intel(R) Core(TM) i7-13620H\r\n";
        assert_eq!(
            parse_reg_query_sz(sample).as_deref(),
            Some("13th Gen Intel(R) Core(TM) i7-13620H")
        );
    }

    #[test]
    fn resolves_folder_target_for_directories_and_files() {
        let dir = tempfile::tempdir().expect("tempdir");
        let file = dir.path().join("disk.qcow2");
        std::fs::write(&file, b"").expect("create file");

        assert_eq!(resolve_folder_target(dir.path()), dir.path());
        assert_eq!(resolve_folder_target(&file), dir.path());
    }

    #[test]
    fn open_in_file_manager_errors_for_missing_folder() {
        let dir = tempfile::tempdir().expect("tempdir");
        let missing = dir.path().join("does-not-exist").join("disk.qcow2");
        assert!(open_in_file_manager(&missing).is_err());
    }

    #[test]
    fn focus_window_by_pid_errors_gracefully_for_invalid_pid() {
        assert!(focus_window_by_pid(u32::MAX).is_err());
    }

    #[test]
    fn encodes_powershell_utf16le_base64_accurately() {
        // "abc" in UTF-16LE is [0x61, 0x00, 0x62, 0x00, 0x63, 0x00] -> "YQBiAGMA"
        assert_eq!(encode_powershell_utf16le_base64("abc"), "YQBiAGMA");
        // "A" in UTF-16LE is [0x41, 0x00] -> "QQA="
        assert_eq!(encode_powershell_utf16le_base64("A"), "QQA=");
    }

    #[test]
    fn windows_focus_script_uses_attach_thread_input_and_topmost_pulse() {
        let script = build_windows_focus_script(4242);
        assert!(script.contains("Get-Process -Id 4242"));
        assert!(script.contains("AttachThreadInput"));
        assert!(script.contains("GetForegroundWindow"));
        assert!(script.contains("BringWindowToTop"));
        assert!(script.contains("SetWindowPos($h, [IntPtr](-1)"));
        assert!(script.contains("SetWindowPos($h, [IntPtr](-2)"));
        assert!(script.contains("SetForegroundWindow($h)"));
    }

    #[test]
    fn validate_https_url_accepts_valid_https_urls() {
        let url = "https://www.microsoft.com/software-download/windows11?lang=en&tab=iso";
        assert_eq!(validate_https_url(url).expect("valid https url"), url);
    }

    #[test]
    fn open_external_url_rejects_non_https_and_invalid_urls() {
        for invalid in [
            "",
            "http://example.com/image.iso",
            "file:///etc/passwd",
            "javascript:alert(1)",
            "https://",
            "https:///path-only",
            "https://example.com/\nnewline",
            "https://example.com/\0nul",
            "https://example.com/has space",
            " https://example.com/",
        ] {
            assert!(
                validate_https_url(invalid).is_err(),
                "expected validate_https_url to reject {invalid:?}"
            );
            assert!(
                open_external_url(invalid).is_err(),
                "expected open_external_url to reject {invalid:?}"
            );
        }
    }
}
