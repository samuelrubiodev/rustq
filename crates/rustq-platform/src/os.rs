use std::path::PathBuf;

use rustq_core::AcceleratorKind;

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

#[cfg(test)]
mod tests {
    use super::parse_reg_query_sz;

    #[test]
    fn parses_windows_reg_query_processor_name() {
        let sample = "\r\nHKEY_LOCAL_MACHINE\\HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0\r\n    ProcessorNameString    REG_SZ    13th Gen Intel(R) Core(TM) i7-13620H\r\n";
        assert_eq!(
            parse_reg_query_sz(sample).as_deref(),
            Some("13th Gen Intel(R) Core(TM) i7-13620H")
        );
    }
}
