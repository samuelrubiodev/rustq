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
    ]
}

#[cfg(target_os = "macos")]
pub fn well_known_qemu_dirs() -> Vec<PathBuf> {
    vec![
        PathBuf::from("/opt/homebrew/bin"),
        PathBuf::from("/usr/local/bin"),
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
pub fn available_accelerators() -> Vec<AcceleratorKind> {
    let mut list = vec![AcceleratorKind::Auto];
    if std::path::Path::new("/dev/kvm").exists() {
        list.push(AcceleratorKind::Kvm);
    }
    list.push(AcceleratorKind::Tcg);
    list
}

#[cfg(target_os = "macos")]
pub fn available_accelerators() -> Vec<AcceleratorKind> {
    vec![
        AcceleratorKind::Auto,
        AcceleratorKind::Hvf,
        AcceleratorKind::Tcg,
    ]
}

#[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
pub fn available_accelerators() -> Vec<AcceleratorKind> {
    vec![AcceleratorKind::Auto, AcceleratorKind::Tcg]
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
    #[repr(C)]
    #[allow(dead_code)]
    struct MemoryStatusEx {
        dw_length: u32,
        dw_memory_load: u32,
        ull_total_phys: u64,
        ull_avail_phys: u64,
        ull_total_page_file: u64,
        ull_avail_page_file: u64,
        ull_total_virtual: u64,
        ull_avail_virtual: u64,
        ull_avail_extended_virtual: u64,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GlobalMemoryStatusEx(lp_buffer: *mut MemoryStatusEx) -> i32;
    }

    let mut status = MemoryStatusEx {
        dw_length: std::mem::size_of::<MemoryStatusEx>() as u32,
        dw_memory_load: 0,
        ull_total_phys: 0,
        ull_avail_phys: 0,
        ull_total_page_file: 0,
        ull_avail_page_file: 0,
        ull_total_virtual: 0,
        ull_avail_virtual: 0,
        ull_avail_extended_virtual: 0,
    };

    // SAFETY: `status` is properly initialized with its exact struct byte size as required by Win32.
    let ok = unsafe { GlobalMemoryStatusEx(&mut status) };
    if ok != 0 && status.ull_total_phys > 0 {
        Some(status.ull_total_phys / (1024 * 1024))
    } else {
        None
    }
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
