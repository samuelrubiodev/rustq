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
